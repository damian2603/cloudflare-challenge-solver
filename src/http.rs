use crate::net;
use crate::transport::Jar;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct HttpRequest {
  pub method: String,
  pub url: String,
  pub headers: Vec<(String, String)>,
  pub body: Option<Vec<u8>>,
  pub context: &'static str,
  pub kind: &'static str,
}

#[derive(Clone, Debug, Default)]
pub struct HttpResponse {
  pub status: u16,
  pub headers: Vec<(String, String)>,
  pub body: Vec<u8>,
}

impl HttpResponse {
  pub fn new(status: u16, headers: Vec<(String, String)>, body: Vec<u8>) -> HttpResponse {
    HttpResponse { status, headers, body }
  }
}

pub trait Transport: Send + Sync + 'static {
  fn dispatch(&self, request: HttpRequest, reply: Reply);
}

pub struct Reply {
  id: u64,
  url: String,
  host: String,
  jar: Arc<Mutex<Jar>>,
  sender: Sender<net::Event>,
}

impl Reply {
  pub(crate) fn new(id: u64, url: String, jar: Arc<Mutex<Jar>>, sender: Sender<net::Event>) -> Reply {
    let host = url::Url::parse(&url).ok().and_then(|parsed| parsed.host_str().map(str::to_string)).unwrap_or_default();
    Reply { id, url, host, jar, sender }
  }

  pub fn respond(self, response: HttpResponse) {
    let encoded_size = response.body.len();
    let set_cookies: Vec<String> = response.headers.iter().filter(|(name, _)| name.eq_ignore_ascii_case("set-cookie")).map(|(_, value)| value.clone()).collect();
    let headers: Vec<(String, String)> = response.headers.iter().map(|(name, value)| (name.to_ascii_lowercase(), value.clone())).collect();
    {
      let mut jar = self.jar.lock().expect("cookie jar");
      crate::transport::store_cookies(&mut jar, &self.host, &set_cookies);
      if headers.iter().any(|(name, _)| name == "accept-ch" || name == "critical-ch") {
        if let Some(origin) = url::Url::parse(&self.url).ok().map(|parsed| parsed.origin().ascii_serialization()) {
          if !jar.high_entropy_origins.contains(&origin) {
            jar.high_entropy_origins.push(origin);
          }
        }
      }
    }
    let encoding = headers.iter().find(|(name, _)| name == "content-encoding").map(|(_, value)| value.trim().to_ascii_lowercase()).unwrap_or_default();
    let body = crate::transport::decode_body(&response.body, &encoding);
    let decoded = net::Response { status: response.status, headers, body, url: self.url, protocol: "h2".into(), encoded_size };
    let _ = self.sender.send(net::Event::Net(self.id, Ok(decoded)));
  }

  /// Process a response from a custom transport using this reply's cookie jar.
  /// This keeps custom transports on the same cookie/Client-Hints path as the
  /// built-in transport.
  pub fn respond_custom(self, response: HttpResponse) {
    self.respond(response);
  }

  pub fn fail(self, reason: impl Into<String>) {
    let _ = self.sender.send(net::Event::Net(self.id, Err(reason.into())));
  }

  pub fn url(&self) -> &str {
    &self.url
  }
}
