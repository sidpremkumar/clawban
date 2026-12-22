//! Just enough HTTP/1.1 for the bridge: a request line, strict headers, and a body whose length is given.

use std::borrow::Cow;

/// Most bytes of request line and headers.
pub const MOST_HEAD: usize = 64 * 1024;
/// Most bytes of body.
pub const MOST_BODY: usize = 8 * 1024 * 1024;

const END_OF_HEAD: &[u8] = b"\r\n\r\n";

/// The statuses the server answers with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    BadRequest,
    Unauthorized,
    Forbidden,
    NotFound,
    TooLarge,
    Unavailable,
}

impl Status {
    const fn line(self) -> &'static str {
        match self {
            Self::Ok => "200 OK",
            Self::BadRequest => "400 Bad Request",
            Self::Unauthorized => "401 Unauthorized",
            Self::Forbidden => "403 Forbidden",
            Self::NotFound => "404 Not Found",
            Self::TooLarge => "413 Payload Too Large",
            Self::Unavailable => "503 Service Unavailable",
        }
    }
}

/// Why a request is refused before anybody looks at what it asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Malformed {
    #[error("Request headers exceed limit.")]
    HeadTooLarge,
    #[error("Malformed HTTP request line.")]
    RequestLine,
    #[error("Malformed HTTP header line.")]
    HeaderLine,
    #[error("Transfer-Encoding is not supported.")]
    TransferEncoding,
    #[error("Duplicate {0} header.")]
    Twice(&'static str),
    #[error("Invalid Content-Length header.")]
    Length,
    #[error("Request body exceeds {MOST_BODY} byte limit.")]
    BodyTooLarge,
}

impl Malformed {
    pub const fn status(self) -> Status {
        match self {
            Self::BodyTooLarge => Status::TooLarge,
            _ => Status::BadRequest,
        }
    }
}

/// The request line and the headers that count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    pub method: String,
    /// Without its query.
    pub path: String,
    pub host: Option<String>,
    /// There is an `Origin` header, whatever it says: a web page sent this.
    pub has_origin: bool,
    pub authorization: Option<String>,
    pub body_length: usize,
    /// Where the body starts.
    pub length: usize,
}

impl Head {
    /// Reads the head of a request from what has arrived so far. `None` when it isn't all there yet.
    pub fn parse(bytes: &[u8]) -> Result<Option<Self>, Malformed> {
        let end = bytes
            .windows(END_OF_HEAD.len())
            .take(MOST_HEAD + 1)
            .position(|w| w == END_OF_HEAD);
        let Some(end) = end else {
            let is_too_long = bytes.len() > MOST_HEAD;
            return if is_too_long {
                Err(Malformed::HeadTooLarge)
            } else {
                Ok(None)
            };
        };
        let text = String::from_utf8_lossy(&bytes[..end]);
        let mut lines = text.split("\r\n");
        let mut words = lines.next().unwrap_or_default().split_ascii_whitespace();
        let (Some(method), Some(target)) = (words.next(), words.next()) else {
            return Err(Malformed::RequestLine);
        };
        let mut head = Self {
            method: method.to_ascii_uppercase(),
            path: target.split('?').next().unwrap_or("/").to_owned(),
            host: None,
            has_origin: false,
            authorization: None,
            body_length: 0,
            length: end + END_OF_HEAD.len(),
        };
        let mut length = None;
        for line in lines.filter(|line| !line.is_empty()) {
            let (name, value) = line.split_once(':').ok_or(Malformed::HeaderLine)?;
            let value = value.trim();
            match name.trim().to_ascii_lowercase().as_str() {
                "transfer-encoding" => return Err(Malformed::TransferEncoding),
                "content-length" if length.is_some() => {
                    return Err(Malformed::Twice("Content-Length"));
                }
                "content-length" => length = Some(value.to_owned()),
                "host" if head.host.is_some() => return Err(Malformed::Twice("Host")),
                "host" => head.host = Some(value.to_owned()),
                "origin" => head.has_origin = true,
                "authorization" => head.authorization = Some(value.to_owned()),
                _ => {}
            }
        }
        if let Some(length) = length {
            head.body_length = body_length(&length)?;
        }
        Ok(Some(head))
    }

    /// The token somebody shows.
    pub fn bearer(&self) -> Option<&str> {
        let token = self.authorization.as_deref()?.strip_prefix("Bearer ")?;
        (!token.is_empty()).then_some(token)
    }

    /// It was sent to this server by a loopback name. A page that got its own name to lead here has another `Host`.
    pub fn is_for(&self, port: u16) -> bool {
        let host = self.host.as_deref().unwrap_or_default().to_lowercase();
        host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}")
    }
}

/// Digits only: no sign, no space, no list.
fn body_length(text: &str) -> Result<usize, Malformed> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Malformed::Length);
    }
    // One too long for a number is too long for a body.
    let length = text.parse().unwrap_or(usize::MAX);
    if length > MOST_BODY {
        return Err(Malformed::BodyTooLarge);
    }
    Ok(length)
}

/// An answer, always JSON.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: Status,
    pub body: Cow<'static, [u8]>,
}

impl Response {
    /// `{"error": "…"}`
    pub fn error(status: Status, message: &str) -> Self {
        Self {
            status,
            body: serde_json::json!({ "error": message })
                .to_string()
                .into_bytes()
                .into(),
        }
    }

    /// As it goes over the wire.
    pub fn bytes(&self) -> Vec<u8> {
        let head = format!(
            "HTTP/1.1 {}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            self.status.line(),
            self.body.len()
        );
        [head.as_bytes(), &self.body].concat()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(request: &str) -> Malformed {
        Head::parse(request.as_bytes()).unwrap_err()
    }

    #[test]
    fn malformed_framing_is_refused_at_once() {
        let post = "POST /call HTTP/1.1\r\nHost: 127.0.0.1:1\r\n";
        let cases = [
            ("Content-Length: -1\r\n\r\n", Malformed::Length),
            ("Content-Length: +1\r\n\r\n", Malformed::Length),
            ("Content-Length:\r\n\r\n", Malformed::Length),
            ("Content-Length: 2, 2\r\n\r\n", Malformed::Length),
            (
                "Content-Length: 2\r\ncontent-length: 2\r\n\r\n{}",
                Malformed::Twice("Content-Length"),
            ),
            (
                "Transfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
                Malformed::TransferEncoding,
            ),
            ("Host: other\r\n\r\n", Malformed::Twice("Host")),
            ("no colon\r\n\r\n", Malformed::HeaderLine),
            ("Content-Length: 8388609\r\n\r\n", Malformed::BodyTooLarge),
            (
                "Content-Length: 99999999999999999999999\r\n\r\n",
                Malformed::BodyTooLarge,
            ),
        ];
        for (rest, why) in cases {
            assert_eq!(refused(&format!("{post}{rest}")), why, "{rest:?}");
        }
        assert_eq!(refused("GET\r\n\r\n"), Malformed::RequestLine);
        assert_eq!(refused("\r\n\r\n"), Malformed::RequestLine);
        assert_eq!(Malformed::BodyTooLarge.status(), Status::TooLarge);
        assert_eq!(Malformed::Length.status(), Status::BadRequest);
    }

    #[test]
    fn a_head_over_the_limit_is_refused_whether_or_not_it_ends() {
        let long = format!("GET / HTTP/1.1\r\nX: {}", "a".repeat(MOST_HEAD));
        assert_eq!(refused(&long), Malformed::HeadTooLarge);
        assert_eq!(refused(&format!("{long}\r\n\r\n")), Malformed::HeadTooLarge);
        let most = format!(
            "GET / HTTP/1.1\r\nX: {}\r\n\r\n",
            "a".repeat(MOST_HEAD - 19)
        );
        assert_eq!(most.len(), MOST_HEAD + 4);
        assert!(Head::parse(most.as_bytes()).unwrap().is_some());
    }

    #[test]
    fn a_request_is_read_once_its_head_is_there() {
        let request = "post /call?x=1 HTTP/1.1\r\nHOST: LocalHost:80\r\nAuthorization: Bearer abc\r\nContent-Length: 2\r\n\r\n{}";
        for cut in 0..request.len() - 2 {
            assert_eq!(Head::parse(&request.as_bytes()[..cut]), Ok(None));
        }
        let head = Head::parse(request.as_bytes()).unwrap().unwrap();
        assert_eq!(
            (head.method.as_str(), head.path.as_str()),
            ("POST", "/call")
        );
        assert_eq!(&request[head.length..], "{}");
        assert_eq!((head.body_length, head.bearer()), (2, Some("abc")));
        assert!(head.is_for(80) && !head.is_for(81) && !head.has_origin);
    }

    #[test]
    fn only_a_loopback_name_with_the_port_is_this_server() {
        let is_ours = |host: &str| {
            let text = format!("GET / HTTP/1.1\r\n{host}\r\n\r\n");
            Head::parse(text.as_bytes()).unwrap().unwrap().is_for(80)
        };
        assert!(is_ours("Host: 127.0.0.1:80") && is_ours("Host: localhost:80"));
        for host in [
            "Host: evil.example:80",
            "Host: 127.0.0.1",
            "Host: 127.0.0.1:81",
            "Host: 127.0.0.1:80.evil.example",
            "Host: 127.0.0.1:80\nOrigin: x",
            "Host:",
            "X: y",
        ] {
            assert!(!is_ours(host), "{host:?}");
        }
    }

    #[test]
    fn an_empty_origin_doesnt_hide_another() {
        for lines in ["Origin: https://evil.example\r\nOrigin:", "Origin:"] {
            let text = format!("GET / HTTP/1.1\r\n{lines}\r\n\r\n");
            assert!(Head::parse(text.as_bytes()).unwrap().unwrap().has_origin);
        }
    }

    #[test]
    fn an_answer_says_how_long_it_is() {
        let bytes = Response::error(Status::Forbidden, "no \"entry\"").bytes();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.starts_with("HTTP/1.1 403 Forbidden\r\n"), "{text}");
        let body = r#"{"error":"no \"entry\""}"#;
        assert!(text.contains(&format!("Content-Length: {}\r\n", body.len())));
        assert!(text.ends_with(&format!("\r\n\r\n{body}")));
        let unavailable = Response::error(Status::Unavailable, "").bytes();
        assert!(unavailable.starts_with(b"HTTP/1.1 503 Service Unavailable\r\n"));
    }
}
