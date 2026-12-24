use std::fmt;
use std::time::Duration;

#[derive(Clone, Debug)]
pub enum Error {
  Target(String),
  Country(String),
  Proxy(String),
  Machine(String),
  Document(String),
  Unsolved { elapsed: Duration, script_errors: Vec<String> },
  TurnstileUnsupported { elapsed: Duration },
  HeapExhausted { limit_mb: usize, elapsed: Duration },
  NetworkStalled { host: String, limit: Duration, elapsed: Duration },
  Cancelled { elapsed: Duration },
}

impl fmt::Display for Error {
  fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Error::Target(reason) => write!(out, "target url rejected: {reason}"),
      Error::Country(code) => write!(out, "no time zone known for country {code}"),
      Error::Proxy(reason) => write!(out, "proxy rejected: {reason}"),
      Error::Machine(reason) => write!(out, "machine profile rejected: {reason}"),
      Error::Document(reason) => write!(out, "document request failed: {reason}"),
      Error::Unsolved { elapsed, script_errors } => write!(out, "challenge not solved in {:.0} ms, {} script errors", elapsed.as_secs_f64() * 1000.0, script_errors.len()),
      Error::TurnstileUnsupported { elapsed } => write!(out, "Turnstile reported unsupported_browser after {:.0} ms", elapsed.as_secs_f64() * 1000.0),
      Error::HeapExhausted { limit_mb, elapsed } => write!(out, "script heap reached its {limit_mb} MB limit after {:.0} ms, solve stopped", elapsed.as_secs_f64() * 1000.0),
      Error::Cancelled { elapsed } => write!(out, "solve cancelled after {:.0} ms", elapsed.as_secs_f64() * 1000.0),
      Error::NetworkStalled { host, limit, elapsed } => write!(out, "request to {host} got no answer within {:.0} ms after {:.0} ms, solve stopped", limit.as_secs_f64() * 1000.0, elapsed.as_secs_f64() * 1000.0),
    }
  }
}

impl std::error::Error for Error {}
