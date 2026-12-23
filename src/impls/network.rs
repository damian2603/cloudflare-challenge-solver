use super::util::*;
use crate::bindings::{v8_str, Kind, Throw};
use crate::dom::{ObjId, RealmId};
use crate::h;
use crate::host::{self, with, Backing, EventData};
use crate::impls::Entry;
use crate::net::{self, Request, Response};

pub struct XhrData {
  pub realm: RealmId,
  pub state: u16,
  pub method: String,
  pub url: String,
  pub headers: Vec<(String, String)>,
  pub response: Option<Response>,
  pub response_type: String,
  pub send_flag: bool,
  pub aborted: bool,
  pub timeout: u32,
  pub with_credentials: bool,
}

fn this_xhr<'s, R>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, f: impl FnOnce(&mut XhrData) -> R) -> Result<R, Throw> {
  host::this_data::<XhrData, _>(scope, args, f)
}

h!(xhr_constructor(scope, args, rv) {
  let realm = host::realm_of_context(scope);
  host::adopt_this(scope, args.this(), Backing::Data(Box::new(XhrData { realm, state: 0, method: "GET".into(), url: String::new(), headers: Vec::new(), response: None, response_type: String::new(), send_flag: false, aborted: false, timeout: 0, with_credentials: false })));
  Ok(())
});

h!(xhr_open(scope, args, rv) {
  need(args, 2, "open", "XMLHttpRequest")?;
  let method = arg_string(scope, args, 0)?;
  let url = arg_string(scope, args, 1)?;
  let realm = this_xhr(scope, args, |data| data.realm)?;
  let base = with(|host| host.realms[realm as usize].url.clone());
  let resolved = crate::impls::location::resolve_url(&base, &url);
  let upper = method.to_ascii_uppercase();
  let method = if matches!(upper.as_str(), "GET" | "POST" | "PUT" | "DELETE" | "HEAD" | "OPTIONS" | "PATCH") { upper } else { method };
  this_xhr(scope, args, |data| {
    data.method = method;
    data.url = resolved;
    data.state = 1;
    data.headers.clear();
    data.response = None;
    data.send_flag = false;
    data.aborted = false;
  })?;
  let id = host::this_obj(scope, args)?;
  fire_simple(scope, id, "readystatechange");
  Ok(())
});

h!(xhr_set_request_header(scope, args, rv) {
  need(args, 2, "setRequestHeader", "XMLHttpRequest")?;
  let name = arg_string(scope, args, 0)?;
  let value = arg_string(scope, args, 1)?;
  let state = this_xhr(scope, args, |data| data.state)?;
  if state != 1 {
    return Err(Throw::Dom("InvalidStateError", "Failed to execute 'setRequestHeader' on 'XMLHttpRequest': The object's state must be OPENED.".into()));
  }
  this_xhr(scope, args, |data| match data.headers.iter_mut().find(|(existing, _)| existing.eq_ignore_ascii_case(&name)) {
    Some(entry) => entry.1 = format!("{}, {}", entry.1, value),
    None => data.headers.push((name.to_ascii_lowercase(), value)),
  })?;
  Ok(())
});

fn fire_simple<'s>(scope: &mut v8::PinScope<'s, '_>, target: ObjId, kind: &str) {
  crate::impls::events::fire(scope, target, kind, false, false);
}

fn fire_progress<'s>(scope: &mut v8::PinScope<'s, '_>, target: ObjId, kind: &str, loaded: f64, total: f64) {
  let realm = with(|host| host.objects[target as usize].realm);
  let mut data = EventData::new(kind, false, false, true, host::realm_now(realm));
  let computable = total > 0.0;
  let computable_value: v8::Local<v8::Value> = v8::Boolean::new(scope, computable).into();
  data.extra.insert("lengthComputable".into(), v8::Global::new(scope, computable_value));
  let loaded_value: v8::Local<v8::Value> = v8::Number::new(scope, loaded).into();
  data.extra.insert("loaded".into(), v8::Global::new(scope, loaded_value));
  let total_value: v8::Local<v8::Value> = v8::Number::new(scope, total).into();
  data.extra.insert("total".into(), v8::Global::new(scope, total_value));
  let (event, _) = crate::impls::events::create_event(scope, realm, "ProgressEvent", data);
  crate::impls::events::dispatch(scope, target, event);
}

fn set_state(id: ObjId, state: u16) {
  host::data_mut::<XhrData, _>(id, |data| data.state = state);
}

fn extract_body<'s>(scope: &mut v8::PinScope<'s, '_>, value: v8::Local<'s, v8::Value>, headers: &mut Vec<(String, String)>) -> Vec<u8> {
  let is_binary = value.is_array_buffer() || value.is_array_buffer_view();
  let blob = if is_binary { None } else { value.to_object(scope).filter(|_| value.is_object()).and_then(|object| host::obj_id(scope, object)).and_then(|id| host::data_ref::<crate::impls::misc::BlobData, _>(id, |blob| (blob.bytes.clone(), blob.kind.clone()))) };
  let (bytes, content_type) = match blob {
    Some((bytes, kind)) => (bytes, Some(kind).filter(|kind| !kind.is_empty())),
    None if is_binary => (crate::impls::misc::bytes_of(scope, value).unwrap_or_default(), None),
    None => (value.to_rust_string_lossy(scope).into_bytes(), Some("text/plain;charset=UTF-8".to_string())),
  };
  if let Some(content_type) = content_type {
    if !headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("content-type")) {
      headers.push(("content-type".into(), content_type));
    }
  }
  bytes
}

h!(xhr_send(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  let (realm, method, url, headers, state) = this_xhr(scope, args, |data| (data.realm, data.method.clone(), data.url.clone(), data.headers.clone(), data.state))?;
  if state != 1 {
    return Err(Throw::Dom("InvalidStateError", "Failed to execute 'send' on 'XMLHttpRequest': The object's state must be OPENED.".into()));
  }
  let mut headers = headers;
  let body = if args.length() > 0 && !args.get(0).is_null_or_undefined() && method != "GET" && method != "HEAD" { Some(extract_body(scope, args.get(0), &mut headers)) } else { None };
  this_xhr(scope, args, |data| data.send_flag = true)?;
  let (label, referrer) = with(|host| (host.realms[realm as usize].label, host.realms[realm as usize].url.clone()));
  let request = Request { method, url: url.clone(), headers, body: body.clone(), context: label, kind: "xhr", referrer: Some(referrer) };
  fire_progress(scope, id, "loadstart", 0.0, 0.0);
  net::send(
    request,
    Box::new(move |scope, response| {
      let aborted = host::data_ref::<XhrData, _>(id, |data| data.aborted).unwrap_or(true);
      if aborted {
        return;
      }
      let context = host::context_of(scope, realm);
      let scope = &mut v8::ContextScope::new(scope, context);
      match response {
        Ok(response) => {
          let length = response.body.len() as f64;
          host::data_mut::<XhrData, _>(id, |data| data.response = Some(response));
          set_state(id, 2);
          fire_simple(scope, id, "readystatechange");
          set_state(id, 3);
          fire_simple(scope, id, "readystatechange");
          fire_progress(scope, id, "progress", length, length);
          set_state(id, 4);
          host::data_mut::<XhrData, _>(id, |data| data.send_flag = false);
          fire_simple(scope, id, "readystatechange");
          fire_progress(scope, id, "load", length, length);
          fire_progress(scope, id, "loadend", length, length);
        }
        Err(error) => {
          host::log(format!("xhr failed: {error}"));
          set_state(id, 4);
          host::data_mut::<XhrData, _>(id, |data| data.send_flag = false);
          fire_simple(scope, id, "readystatechange");
          fire_progress(scope, id, "error", 0.0, 0.0);
          fire_progress(scope, id, "loadend", 0.0, 0.0);
        }
      }
    }),
  );
  Ok(())
});

h!(xhr_abort(scope, args, rv) {
  this_xhr(scope, args, |data| {
    data.aborted = true;
    data.state = 0;
  })?;
  Ok(())
});

h!(xhr_ready_state(scope, args, rv) {
  rv.set_uint32(this_xhr(scope, args, |data| data.state)? as u32);
  Ok(())
});

h!(xhr_status(scope, args, rv) {
  let status = this_xhr(scope, args, |data| if data.state >= 2 { data.response.as_ref().map(|response| response.status).unwrap_or(0) } else { 0 })?;
  rv.set_uint32(status as u32);
  Ok(())
});

h!(xhr_status_text(scope, args, rv) {
  let status = this_xhr(scope, args, |data| data.response.as_ref().map(|response| response.status).unwrap_or(0))?;
  let text = if status == 0 { "" } else { status_text(status) };
  set_str(scope, rv, text)
});

pub fn status_text(status: u16) -> &'static str {
  match status {
    200 => "",
    _ => "",
  }
}

h!(xhr_response_text(scope, args, rv) {
  let text = this_xhr(scope, args, |data| if data.state >= 3 { data.response.as_ref().map(|response| String::from_utf8_lossy(&response.body).into_owned()) } else { None })?;
  set_str(scope, rv, &text.unwrap_or_default())
});

h!(xhr_response(scope, args, rv) {
  let (kind, body, state) = this_xhr(scope, args, |data| (data.response_type.clone(), data.response.as_ref().map(|response| response.body.clone()), data.state))?;
  match kind.as_str() {
    "arraybuffer" => match body.filter(|_| state == 4) {
      Some(body) => rv.set(crate::impls::frames::new_array_buffer(scope, &body).into()),
      None => rv.set_null(),
    },
    "json" => match body.filter(|_| state == 4) {
      Some(body) => {
        let text = v8_str(scope, &String::from_utf8_lossy(&body));
        match v8::json::parse(scope, text) {
          Some(value) => rv.set(value),
          None => rv.set_null(),
        }
      }
      None => rv.set_null(),
    },
    _ => {
      let text = if state >= 3 { body.map(|body| String::from_utf8_lossy(&body).into_owned()).unwrap_or_default() } else { String::new() };
      rv.set(v8_str(scope, &text).into());
    }
  }
  Ok(())
});

h!(xhr_response_type(scope, args, rv) {
  let kind = this_xhr(scope, args, |data| data.response_type.clone())?;
  set_str(scope, rv, &kind)
});

h!(xhr_set_response_type(scope, args, rv) {
  let kind = arg_string(scope, args, 0)?;
  if matches!(kind.as_str(), "" | "arraybuffer" | "blob" | "document" | "json" | "text") {
    this_xhr(scope, args, |data| data.response_type = kind)?;
  }
  Ok(())
});

h!(xhr_response_url(scope, args, rv) {
  let url = this_xhr(scope, args, |data| if data.state >= 2 { data.url.clone() } else { String::new() })?;
  set_str(scope, rv, &url)
});

h!(xhr_get_response_header(scope, args, rv) {
  let name = arg_string(scope, args, 0)?;
  let value = this_xhr(scope, args, |data| data.response.as_ref().filter(|_| data.state >= 2).and_then(|response| response.header(&name).map(str::to_string)))?;
  set_opt_str(scope, rv, value.as_deref())
});

h!(xhr_get_all_response_headers(scope, args, rv) {
  let text = this_xhr(scope, args, |data| {
    data
      .response
      .as_ref()
      .filter(|_| data.state >= 2)
      .map(|response| {
        let mut headers: Vec<(String, String)> = response.headers.iter().filter(|(name, _)| !name.starts_with(':') && !name.eq_ignore_ascii_case("set-cookie")).map(|(name, value)| (name.to_ascii_lowercase(), value.clone())).collect();
        headers.sort_by(|left, right| left.0.cmp(&right.0));
        headers.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect::<String>()
      })
      .unwrap_or_default()
  })?;
  set_str(scope, rv, &text)
});

h!(xhr_timeout(scope, args, rv) {
  rv.set_uint32(this_xhr(scope, args, |data| data.timeout)?);
  Ok(())
});

h!(xhr_set_timeout(scope, args, rv) {
  let value = arg_u32(scope, args, 0)?;
  this_xhr(scope, args, |data| data.timeout = value)?;
  Ok(())
});

h!(xhr_with_credentials(scope, args, rv) {
  rv.set_bool(this_xhr(scope, args, |data| data.with_credentials)?);
  Ok(())
});

h!(xhr_set_with_credentials(scope, args, rv) {
  let value = arg_bool(scope, args, 0);
  this_xhr(scope, args, |data| data.with_credentials = value)?;
  Ok(())
});

h!(xhr_upload(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  let realm = with(|host| host.objects[id as usize].realm);
  let object = crate::impls::window::singleton(scope, realm, "xhr-upload", "XMLHttpRequestUpload", || Backing::Plain);
  rv.set(object.into());
  Ok(())
});

pub struct ResponseData {
  pub response: Response,
  pub used: bool,
}

fn make_response<'s>(scope: &mut v8::PinScope<'s, '_>, realm: RealmId, response: Response) -> v8::Local<'s, v8::Object> {
  host::wrap_new(scope, Backing::Data(Box::new(ResponseData { response, used: false })), realm, "Response")
}

pub fn fetch<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, rv: &mut v8::ReturnValue<'s, v8::Value>) -> crate::bindings::Res {
  need(args, 1, "fetch", "Window")?;
  let realm = host::realm_of_context(scope);
  let input = args.get(0);
  let url = match input.to_object(scope).filter(|_| input.is_object()).and_then(|object| get_prop(scope, object, "url")).filter(|value| value.is_string()) {
    Some(url) => url.to_rust_string_lossy(scope),
    None => arg_string(scope, args, 0)?,
  };
  let init = args.get(1);
  let method = dict_string(scope, init, "method").unwrap_or_else(|| "GET".into()).to_ascii_uppercase();
  let body_value = dict_value(scope, init, "body").filter(|value| !value.is_null_or_undefined());
  let mut headers = Vec::new();
  if let Some(header_value) = dict_value(scope, init, "headers") {
    if let Some(object) = header_value.to_object(scope) {
      if let Some(names) = object.get_own_property_names(scope, Default::default()) {
        for index in 0..names.length() {
          let key = names.get_index(scope, index).unwrap();
          let value = object.get(scope, key).unwrap();
          headers.push((key.to_rust_string_lossy(scope).to_ascii_lowercase(), value.to_rust_string_lossy(scope)));
        }
      }
    }
  }
  let body = body_value.map(|value| extract_body(scope, value, &mut headers));
  let credentials = dict_string(scope, init, "credentials");
  if credentials.as_deref() == Some("omit") {
    headers.push(("x-credentials".into(), "omit".into()));
  }
  let (label, base) = with(|host| (host.realms[realm as usize].label, host.realms[realm as usize].url.clone()));
  let resolved = crate::impls::location::resolve_url(&base, &url);
  let resolver = v8::PromiseResolver::new(scope).unwrap();
  let promise = resolver.get_promise(scope);
  let resolver = v8::Global::new(scope, resolver);
  let request = Request { method, url: resolved, headers, body, context: label, kind: "fetch", referrer: Some(base) };
  net::send(
    request,
    Box::new(move |scope, response| {
      let context = host::context_of(scope, realm);
      let scope = &mut v8::ContextScope::new(scope, context);
      let resolver = v8::Local::new(scope, &resolver);
      match response {
        Ok(response) => {
          let object = make_response(scope, realm, response);
          resolver.resolve(scope, object.into());
        }
        Err(error) => {
          let message = v8_str(scope, &format!("Failed to fetch ({error})"));
          let exception = v8::Exception::type_error(scope, message);
          resolver.reject(scope, exception);
        }
      }
    }),
  );
  rv.set(promise.into());
  Ok(())
}

fn this_response<'s, R>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, f: impl FnOnce(&mut ResponseData) -> R) -> Result<R, Throw> {
  host::this_data::<ResponseData, _>(scope, args, f)
}

h!(response_status(scope, args, rv) {
  rv.set_uint32(this_response(scope, args, |data| data.response.status)? as u32);
  Ok(())
});

h!(response_ok(scope, args, rv) {
  rv.set_bool(this_response(scope, args, |data| (200..300).contains(&data.response.status))?);
  Ok(())
});

h!(response_url(scope, args, rv) {
  let url = this_response(scope, args, |data| data.response.url.clone())?;
  set_str(scope, rv, &url)
});

h!(response_type(scope, args, rv) {
  set_str(scope, rv, "basic")
});

h!(response_status_text(scope, args, rv) {
  set_str(scope, rv, "")
});

h!(response_redirected(scope, args, rv) {
  rv.set_bool(false);
  Ok(())
});

fn body_promise<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, rv: &mut v8::ReturnValue<'s, v8::Value>, mode: &str) -> crate::bindings::Res {
  let body = this_response(scope, args, |data| {
    data.used = true;
    data.response.body.clone()
  })?;
  let resolver = v8::PromiseResolver::new(scope).unwrap();
  let value: v8::Local<v8::Value> = match mode {
    "text" => v8_str(scope, &String::from_utf8_lossy(&body)).into(),
    "json" => {
      let text = v8_str(scope, &String::from_utf8_lossy(&body));
      match v8::json::parse(scope, text) {
        Some(value) => value,
        None => {
          let message = v8_str(scope, "Unexpected end of JSON input");
          let error = v8::Exception::syntax_error(scope, message);
          resolver.reject(scope, error);
          rv.set(resolver.get_promise(scope).into());
          return Ok(());
        }
      }
    }
    _ => crate::impls::frames::new_array_buffer(scope, &body).into(),
  };
  resolver.resolve(scope, value);
  rv.set(resolver.get_promise(scope).into());
  Ok(())
}

h!(response_text(scope, args, rv) {
  body_promise(scope, args, rv, "text")
});

h!(response_json(scope, args, rv) {
  body_promise(scope, args, rv, "json")
});

h!(response_array_buffer(scope, args, rv) {
  body_promise(scope, args, rv, "arraybuffer")
});

h!(response_headers(scope, args, rv) {
  let headers = this_response(scope, args, |data| data.response.headers.clone())?;
  let realm = host::realm_of_context(scope);
  let object = host::wrap_new(scope, Backing::Data(Box::new(HeadersData(headers))), realm, "Headers");
  rv.set(object.into());
  Ok(())
});

pub struct HeadersData(pub Vec<(String, String)>);

h!(headers_get(scope, args, rv) {
  let name = arg_string(scope, args, 0)?.to_ascii_lowercase();
  let value = host::this_data::<HeadersData, _>(scope, args, |data| data.0.iter().find(|(key, _)| key.eq_ignore_ascii_case(&name)).map(|(_, value)| value.clone()))?;
  set_opt_str(scope, rv, value.as_deref())
});

h!(headers_has(scope, args, rv) {
  let name = arg_string(scope, args, 0)?.to_ascii_lowercase();
  let found = host::this_data::<HeadersData, _>(scope, args, |data| data.0.iter().any(|(key, _)| key.eq_ignore_ascii_case(&name)))?;
  rv.set_bool(found);
  Ok(())
});

h!(headers_for_each(scope, args, rv) {
  let callback = args.get(0);
  if !callback.is_function() {
    return Err(Throw::Type("Failed to execute 'forEach' on 'Headers': The callback provided as parameter 1 is not a function.".into()));
  }
  let mut pairs = host::this_data::<HeadersData, _>(scope, args, |data| data.0.iter().filter(|(name, _)| !name.eq_ignore_ascii_case("set-cookie")).map(|(name, value)| (name.to_ascii_lowercase(), value.clone())).collect::<Vec<_>>())?;
  pairs.sort_by(|left, right| left.0.cmp(&right.0));
  let this_arg = args.get(1);
  let owner: v8::Local<v8::Value> = args.this().into();
  let function = v8::Local::<v8::Function>::try_from(callback).unwrap();
  for (name, value) in pairs {
    let name = v8_str(scope, &name).into();
    let value = v8_str(scope, &value).into();
    if function.call(scope, this_arg, &[value, name, owner]).is_none() {
      return Err(Throw::Pending);
    }
  }
  Ok(())
});

h!(headers_constructor(scope, args, rv) {
  host::adopt_this(scope, args.this(), Backing::Data(Box::new(HeadersData(Vec::new()))));
  Ok(())
});

pub fn entries() -> Vec<Entry> {
  use Kind::*;
  vec![
    ("XMLHttpRequest", "constructor", Construct, xhr_constructor),
    ("XMLHttpRequest", "open", Method, xhr_open),
    ("XMLHttpRequest", "setRequestHeader", Method, xhr_set_request_header),
    ("XMLHttpRequest", "send", Method, xhr_send),
    ("XMLHttpRequest", "abort", Method, xhr_abort),
    ("XMLHttpRequest", "readyState", Get, xhr_ready_state),
    ("XMLHttpRequest", "status", Get, xhr_status),
    ("XMLHttpRequest", "statusText", Get, xhr_status_text),
    ("XMLHttpRequest", "responseText", Get, xhr_response_text),
    ("XMLHttpRequest", "response", Get, xhr_response),
    ("XMLHttpRequest", "responseType", Get, xhr_response_type),
    ("XMLHttpRequest", "responseType", Set, xhr_set_response_type),
    ("XMLHttpRequest", "responseURL", Get, xhr_response_url),
    ("XMLHttpRequest", "getResponseHeader", Method, xhr_get_response_header),
    ("XMLHttpRequest", "getAllResponseHeaders", Method, xhr_get_all_response_headers),
    ("XMLHttpRequest", "timeout", Get, xhr_timeout),
    ("XMLHttpRequest", "timeout", Set, xhr_set_timeout),
    ("XMLHttpRequest", "withCredentials", Get, xhr_with_credentials),
    ("XMLHttpRequest", "withCredentials", Set, xhr_set_with_credentials),
    ("XMLHttpRequest", "upload", Get, xhr_upload),
    ("Response", "status", Get, response_status),
    ("Response", "ok", Get, response_ok),
    ("Response", "url", Get, response_url),
    ("Response", "type", Get, response_type),
    ("Response", "statusText", Get, response_status_text),
    ("Response", "redirected", Get, response_redirected),
    ("Response", "text", Method, response_text),
    ("Response", "json", Method, response_json),
    ("Response", "arrayBuffer", Method, response_array_buffer),
    ("Response", "headers", Get, response_headers),
    ("Headers", "constructor", Construct, headers_constructor),
    ("Headers", "get", Method, headers_get),
    ("Headers", "forEach", Method, headers_for_each),
    ("Headers", "has", Method, headers_has),
  ]
}
