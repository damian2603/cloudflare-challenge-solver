use crate::bindings::v8_str;
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

const DEFAULT_RATE_PER_MS: f64 = 177.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Role {
  Best,
  Count,
  Bits,
}

/// The proof of work the challenge sends its hashing workers: hash `prefix + nonce + salt` for `budget_ms` and report the nonce with the most leading zero bits.
#[derive(Debug)]
pub struct Job {
  budget_ms: f64,
  prefix: String,
  salt: String,
  outer: String,
  fields: Vec<(String, Role)>,
}

/// Whether workers answer the proof of work natively instead of evaluating it. `CF_NATIVE_POW=0` turns it off.
pub fn enabled() -> bool {
  std::env::var("CF_NATIVE_POW").map(|value| value != "0").unwrap_or(true)
}

fn rate_per_ms() -> f64 {
  std::env::var("CF_POW_RATE").ok().and_then(|value| value.parse().ok()).filter(|rate: &f64| *rate > 0.0).unwrap_or(DEFAULT_RATE_PER_MS)
}

fn config_entries(code: &str) -> Option<Vec<(String, String)>> {
  let rest = code.trim_start().strip_prefix("var ")?;
  let open = rest.find("={")?;
  if !rest[..open].chars().all(|character| character.is_ascii_alphanumeric() || character == '_' || character == '$') {
    return None;
  }
  let body = &rest[open + 2..];
  let close = body.find('}')?;
  let mut entries = Vec::new();
  for entry in body[..close].split(',') {
    let (key, value) = entry.split_once(':')?;
    entries.push((key.trim().to_string(), value.trim().to_string()));
  }
  Some(entries)
}

fn quoted(text: &str, open: char) -> Option<(&str, &str)> {
  let inner = text.strip_prefix(open)?;
  let end = inner.find(open)?;
  Some((&inner[..end], &inner[end + 1..]))
}

fn identifier(text: &str) -> (&str, &str) {
  let end = text.find(|character: char| !(character.is_ascii_alphanumeric() || character == '_' || character == '$')).unwrap_or(text.len());
  (&text[..end], &text[end..])
}

fn reply_literal(code: &str) -> Option<(String, Vec<(String, String)>)> {
  let start = code.rfind("postMessage({")? + "postMessage({".len();
  let (outer, rest) = quoted(&code[start..], '"')?;
  let mut rest = rest.strip_prefix(":{")?;
  let mut fields = Vec::new();
  loop {
    let (key, after) = quoted(rest, '"')?;
    let after = after.strip_prefix(':')?;
    let (name, after) = identifier(after);
    if name.is_empty() {
      return None;
    }
    fields.push((key.to_string(), name.to_string()));
    if let Some(next) = after.strip_prefix(',') {
      rest = next;
      continue;
    }
    after.strip_prefix("}})")?;
    break;
  }
  Some((outer.to_string(), fields))
}

/// Recognises the proof-of-work program by its configuration object, its time-budgeted loop and its reply, and reads which reply field carries which result.
pub fn parse(code: &str) -> Option<Job> {
  if !code.contains("while(performance[") {
    return None;
  }
  let config = code.trim_start().strip_prefix("var ")?.split('=').next()?.trim().to_string();
  let entries = config_entries(code)?;
  let mut budget_ms = None;
  let mut prefix = None;
  let mut salt = None;
  for (key, value) in &entries {
    if let Some((text, rest)) = quoted(value, '\'') {
      if !rest.is_empty() {
        return None;
      }
      if text.ends_with('|') {
        prefix = Some((key.clone(), text.to_string()));
      } else if text.len() >= 32 {
        salt = Some((key.clone(), text.to_string()));
      }
    } else if let Ok(number) = value.parse::<f64>() {
      budget_ms = Some(number);
    }
  }
  let (prefix_key, prefix) = prefix?;
  let (salt_key, salt) = salt?;
  if !code.contains(&format!("{config}.{prefix_key}+\"\"+")) || !code.contains(&format!("+{config}.{salt_key})")) {
    return None;
  }
  let (outer, reply) = reply_literal(code)?;
  if reply.len() != 3 {
    return None;
  }
  let mut fields = Vec::new();
  for (key, name) in reply {
    let role = if code.contains(&format!("var {name}=\"\"")) {
      Role::Best
    } else if code.contains(&format!("var {name}=-1")) {
      Role::Bits
    } else if code.contains(&format!("{name}++")) {
      Role::Count
    } else {
      return None;
    };
    fields.push((key, role));
  }
  let roles: Vec<Role> = fields.iter().map(|(_, role)| *role).collect();
  if ![Role::Best, Role::Count, Role::Bits].iter().all(|role| roles.contains(role)) {
    return None;
  }
  Some(Job { budget_ms: budget_ms?, prefix, salt, outer, fields })
}

fn leading_zero_bits(digest: &[u8]) -> i64 {
  let mut bits = 0;
  for byte in digest {
    if *byte == 0 {
      bits += 8;
      continue;
    }
    bits += byte.leading_zeros() as i64;
    break;
  }
  bits
}

/// Hashes `count` consecutive nonces from `start` the way the worker's loop does, keeping the first candidate with strictly more leading zero bits.
pub fn search(job: &Job, start: u64, count: u64) -> (String, i64) {
  let mut best = String::new();
  let mut bits = -1;
  let mut candidate = String::with_capacity(job.prefix.len() + 20);
  for nonce in start..start + count {
    candidate.clear();
    candidate.push_str(&job.prefix);
    candidate.push_str(&nonce.to_string());
    let mut hasher = Sha256::new();
    hasher.update(candidate.as_bytes());
    hasher.update(job.salt.as_bytes());
    let found = leading_zero_bits(&hasher.finalize());
    if found > bits {
      bits = found;
      best.clone_from(&candidate);
    }
  }
  (best, bits)
}

fn math_random<'s>(scope: &mut v8::PinScope<'s, '_>) -> f64 {
  let source = v8_str(scope, "Math.random()");
  v8::Script::compile(scope, source, None).and_then(|script| script.run(scope)).and_then(|value| value.number_value(scope)).unwrap_or(0.5)
}

/// Builds the same native reply for both threaded and in-isolate workers.
pub fn answer<'s>(scope: &mut v8::PinScope<'s, '_>, job: &Job) -> v8::Local<'s, v8::Object> {
  let started = Instant::now();
  let start = (math_random(scope) * 1e4).floor() as u64;
  let jitter = 0.93 + math_random(scope) * 0.14;
  let count = ((rate_per_ms() * job.budget_ms * jitter).round() as u64).max(1);
  let (best, bits) = search(job, start, count);
  let finish = job.budget_ms + 0.2 + math_random(scope);
  let deadline = started + Duration::from_secs_f64(finish / 1000.0);
  if let Some(wait) = deadline.checked_duration_since(Instant::now()) {
    std::thread::sleep(wait);
  }
  let inner = v8::Object::new(scope);
  for (key, role) in &job.fields {
    let name = v8_str(scope, key);
    let value: v8::Local<v8::Value> = match role {
      Role::Best => v8_str(scope, &best).into(),
      Role::Count => v8::Integer::new(scope, count as i32).into(),
      Role::Bits => v8::Integer::new(scope, bits as i32).into(),
    };
    inner.set(scope, name.into(), value);
  }
  let outer = v8::Object::new(scope);
  let name = v8_str(scope, &job.outer);
  outer.set(scope, name.into(), inner.into());
  crate::host::log(format!("native proof of work: {count} hashes from {start}, {bits} bits, answered after {:.1} ms", started.elapsed().as_secs_f64() * 1000.0));
  outer
}

/// Answers the job natively and posts the reply once the budget has elapsed, so the page sees the timing of the evaluated program.
pub fn run<'s>(scope: &mut v8::PinScope<'s, '_>, job: &Job) {
  let reply = answer(scope, job);
  let _ = super::worker_thread::post_to_owner(scope, reply.into());
}

#[cfg(test)]
mod tests {
  use super::*;

  const PROGRAM: &str = r#"var _cfg={ _budget:100,_prefix:'a66dee48aa0fdbab|1796755567299|0|',_salt:'aayiAhPCbdoqQIgZTgQPExNEdJMIRoSJCJRyGhTAmdiLGuauAKuSDORZKEReCzbqKVcGoEFdxUxJbjrlKvabSYnqvocysEaOiWZJvadEGIliYpmzLwwRVEckqONHzHSX'};~function(){var r=performance[x]()+_cfg._budget;var T=0;var p="";var g=-1;var f=0;do{var B=_cfg._prefix+""+f++;var k=await O(B+_cfg._salt);var u=G(k);T++;if(u>g){p=B;g=u}}while(performance[x]()<r);postMessage({"_out":{"_best":p,"_count":T,"_bits":g}})}()"#;

  #[test]
  fn reads_the_program() {
    let job = parse(PROGRAM).expect("proof of work recognised");
    assert_eq!(job.budget_ms, 100.0);
    assert_eq!(job.prefix, "a66dee48aa0fdbab|1796755567299|0|");
    assert_eq!(job.salt.len(), 128);
    assert_eq!(job.outer, "_out");
    assert_eq!(job.fields, vec![("_best".to_string(), Role::Best), ("_count".to_string(), Role::Count), ("_bits".to_string(), Role::Bits)]);
  }

  #[test]
  fn matches_a_recorded_worker_reply() {
    let job = parse(PROGRAM).expect("proof of work recognised");
    let (best, bits) = search(&job, 10916, 1);
    assert_eq!(best, "a66dee48aa0fdbab|1796755567299|0|10916");
    assert_eq!(bits, 14);
  }

  #[test]
  fn ignores_other_programs() {
    assert!(parse("onmessage=function(e){postMessage(e.data)}").is_none());
    assert!(parse("var a={b:1};while(performance[x]()<1){}postMessage({\"o\":{\"a\":b}})").is_none());
  }

  #[test]
  fn refuses_a_changed_hash_input() {
    let reordered = PROGRAM.replace("O(B+_cfg._salt)", "O(_cfg._salt+B)");
    assert!(parse(&reordered).is_none());
  }
}
