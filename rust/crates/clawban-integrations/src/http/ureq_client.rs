//! [`HttpClient`] over `ureq`, trusting the certificates macOS trusts.

use std::io::Read;

use ureq::config::{AutoHeaderValue, Config, ConfigBuilder};
use ureq::http;
use ureq::tls::{RootCerts, TlsConfig};
use ureq::typestate::AgentScope;
use ureq::{Agent, AsSendBody, Body};

use super::{HttpClient, HttpError, Redirects, Request, Response};

/// The real client. Cheap to clone; clones share their connections.
#[derive(Clone, Debug)]
pub struct UreqClient(Agent);

impl Default for UreqClient {
    fn default() -> Self {
        Self::new()
    }
}

/// What every connection of the app has in common.
pub(super) fn config(roots: RootCerts) -> ConfigBuilder<AgentScope> {
    Config::builder()
        .http_status_as_error(false)
        // Proxies named in the environment are not ours to follow.
        .proxy(None)
        .user_agent("Clawban")
        // ureq undoes gzip while it reads; asking for none keeps the size cap and the wire in step.
        .accept_encoding(AutoHeaderValue::None)
        .tls_config(TlsConfig::builder().root_certs(roots).build())
}

impl UreqClient {
    /// A client that verifies certificates the way macOS does.
    pub fn new() -> Self {
        Self(
            config(RootCerts::PlatformVerifier)
                .max_redirects_will_error(false)
                .build()
                .new_agent(),
        )
    }
}

impl HttpClient for UreqClient {
    fn send(&self, request: &Request) -> Result<Response, HttpError> {
        let answer = match &request.body {
            Some(body) => self.run(request, "POST", body.expose().as_slice()),
            None => self.run(request, "GET", ()),
        }?;
        read(answer, request.max_bytes)
    }
}

impl UreqClient {
    fn run(
        &self,
        request: &Request,
        method: &str,
        body: impl AsSendBody,
    ) -> Result<http::Response<Body>, HttpError> {
        let max_redirects = match request.redirects {
            Redirects::Never => 0,
            Redirects::Follow(most) => most,
        };
        let mut sent = http::Request::builder()
            .method(method)
            .uri(request.url.as_str());
        for (name, value) in &request.headers {
            sent = sent.header(*name, value.expose());
        }
        let sent = sent.body(body).map_err(|_| HttpError::InvalidRequest)?;
        let sent = self
            .0
            .configure_request(sent)
            .timeout_global(Some(request.timeout))
            .max_redirects(max_redirects)
            .max_redirects_will_error(max_redirects > 0)
            .build();
        self.0.run(sent).map_err(explain)
    }
}

/// The whole answer, unless it is over `limit` bytes.
pub(super) fn read(mut answer: http::Response<Body>, limit: u64) -> Result<Response, HttpError> {
    let too_large = Err(HttpError::TooLarge { limit });
    if answer.body().content_length().is_some_and(|n| n > limit) {
        return too_large;
    }
    let mut body = Vec::new();
    answer
        .body_mut()
        .as_reader()
        .take(limit + 1)
        .read_to_end(&mut body)
        .map_err(|error| explain(error.into()))?;
    if body.len() as u64 > limit {
        return too_large;
    }
    let headers = answer.headers().iter().filter_map(|(name, value)| {
        Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned()))
    });
    Ok(Response {
        status: answer.status().as_u16(),
        headers: headers.collect(),
        body,
    })
}

/// `ureq`'s error without the variants that quote the address.
pub(super) fn explain(error: ureq::Error) -> HttpError {
    use ureq::Error as E;
    match error {
        E::Timeout(_) => HttpError::TimedOut,
        E::HostNotFound => HttpError::HostNotFound,
        E::TooManyRedirects | E::RedirectFailed => HttpError::TooManyRedirects,
        E::Rustls(error) => HttpError::Tls(error.to_string()),
        E::Tls(why) => HttpError::Tls(why.to_owned()),
        // rustls reports a refused certificate through the stream it was reading.
        E::Io(error) if error.get_ref().is_some_and(|e| e.is::<rustls::Error>()) => {
            HttpError::Tls(error.to_string())
        }
        E::Io(error) => HttpError::Connection(error.to_string()),
        E::Protocol(_) | E::BodyStalled | E::Decompress(..) | E::LargeResponseHeader(..) => {
            HttpError::Connection("the server's answer is malformed".to_owned())
        }
        E::BadUri(_) | E::Http(_) | E::RequireHttpsOnly(_) => HttpError::InvalidRequest,
        _ => HttpError::Connection("no connection".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    use url::Url;

    use super::*;

    /// Answers one request on this machine; joins to what it was sent.
    fn serve(answer: &'static str) -> (Url, JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/path", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(socket.try_clone().unwrap());
            let mut sent = String::new();
            while !sent.ends_with("\r\n\r\n") {
                reader.read_line(&mut sent).unwrap();
            }
            let length = sent.lines().find_map(|line| {
                let line = line.to_lowercase();
                line.strip_prefix("content-length: ")?.parse().ok()
            });
            let mut body = vec![0; length.unwrap_or(0)];
            reader.read_exact(&mut body).unwrap();
            socket.write_all(answer.as_bytes()).unwrap();
            if answer.is_empty() {
                // Says nothing until the client has hung up.
                let _ = reader.read(&mut [0]);
            }
            sent + &String::from_utf8(body).unwrap()
        });
        (url.parse().unwrap(), server)
    }

    #[test]
    fn a_post_carries_its_headers_and_length() {
        let (url, server) = serve("HTTP/1.1 401 No\r\nX-Why: Token\r\nContent-Length: 2\r\n\r\nno");
        let request = Request::post(url, "application/json", b"{}".to_vec())
            .header("Authorization", "Bearer t");
        let answer = UreqClient::new().send(&request).unwrap();
        assert_eq!((answer.status, answer.body.as_slice()), (401, &b"no"[..]));
        assert_eq!(answer.header("x-why"), Some("Token"));
        let sent = server.join().unwrap().to_lowercase();
        assert!(sent.starts_with("post /path http/1.1\r\n"), "{sent}");
        assert!(sent.contains("\r\nauthorization: bearer t\r\n"), "{sent}");
        assert!(sent.contains("\r\ncontent-length: 2\r\n"), "{sent}");
        assert!(sent.ends_with("\r\n\r\n{}"), "{sent}");
    }

    #[test]
    fn a_redirect_is_handed_back_unless_asked_for() {
        let (url, _server) =
            serve("HTTP/1.1 302 Found\r\nLocation: /b\r\nContent-Length: 0\r\n\r\n");
        assert_eq!(
            UreqClient::new().send(&Request::get(url)).unwrap().status,
            302
        );
    }

    #[test]
    fn size_and_time_are_capped() {
        let (url, _server) = serve("HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello");
        let mut request = Request::get(url);
        request.max_bytes = 4;
        let client = UreqClient::new();
        assert_eq!(client.send(&request), Err(HttpError::TooLarge { limit: 4 }));
        let (url, _server) = serve("");
        let request = Request::get(url).timeout(Duration::from_millis(50));
        assert_eq!(client.send(&request), Err(HttpError::TimedOut));
    }
}
