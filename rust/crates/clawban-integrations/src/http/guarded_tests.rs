use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;

use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use ureq::tls::Certificate;

use super::*;
use crate::process::PATIENT;

/// A certificate for `pictures.example`, its key, and the authority that signed it. Made anew for each run, so no key is
/// kept anywhere.
struct TestTls {
    authority: CertificateDer<'static>,
    server: CertificateDer<'static>,
    key: PrivatePkcs8KeyDer<'static>,
}

static TLS: LazyLock<TestTls> = LazyLock::new(|| {
    let mut authority = CertificateParams::default();
    authority.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let authority_key = KeyPair::generate().unwrap();
    let certificate = authority.self_signed(&authority_key).unwrap();
    let issuer = Issuer::new(authority, authority_key);
    let key = KeyPair::generate().unwrap();
    let server = CertificateParams::new(["pictures.example".to_owned()]).unwrap();
    TestTls {
        authority: certificate.der().clone(),
        server: server.signed_by(&key, &issuer).unwrap().der().clone(),
        key: key.serialize_der().into(),
    }
});

const LIMITS: Limits = Limits {
    max_bytes: 64,
    timeout: PATIENT,
    max_redirects: 0,
    content_type: "image/",
};

/// A public address, which the tests' connections are routed away from.
const PUBLIC: &str = "93.184.216.34";

/// Answers every lookup with the same addresses, and counts the lookups.
#[derive(Clone, Debug)]
struct Dns {
    addresses: Vec<IpAddr>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Dns {
    fn new(addresses: &[&str]) -> Self {
        Self {
            addresses: addresses.iter().map(|a| a.parse().unwrap()).collect(),
            asked: Arc::default(),
        }
    }
}

impl Resolver for Dns {
    fn resolve(
        &self,
        uri: &Uri,
        _: &Config,
        _: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let host = uri.host().unwrap().to_owned();
        self.asked.lock().unwrap().push(host);
        let mut out = self.empty();
        for ip in &self.addresses {
            out.push(SocketAddr::new(*ip, 1));
        }
        Ok(out)
    }
}

/// One request the test server got.
struct Seen {
    server_name: Option<String>,
    head: String,
}

/// A TLS server on this machine that gives each connection the next of `answers`.
fn serve(answers: &[&str]) -> (SocketAddr, Receiver<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![TLS.server.clone()], TLS.key.clone_key().into())
        .unwrap();
    let config = Arc::new(config);
    let answers: Vec<String> = answers.iter().map(|a| (*a).to_owned()).collect();
    let (seen, requests) = channel();
    thread::spawn(move || {
        for answer in answers {
            let Ok((socket, _)) = listener.accept() else {
                return;
            };
            let tls = ServerConnection::new(config.clone()).unwrap();
            let mut stream = StreamOwned::new(tls, socket);
            let mut head = Vec::new();
            let mut byte = [0];
            while !head.ends_with(b"\r\n\r\n") {
                // A client that refuses the certificate hangs up here.
                match stream.read(&mut byte) {
                    Ok(1) => head.push(byte[0]),
                    _ => break,
                }
            }
            let _ = seen.send(Seen {
                server_name: stream.conn.server_name().map(str::to_owned),
                head: String::from_utf8(head).unwrap(),
            });
            let _ = stream.write_all(answer.as_bytes());
            stream.conn.send_close_notify();
            let _ = stream.flush();
        }
    });
    (address, requests)
}

/// A client that trusts the test CA and whose connections all end at `server`; also, where they were meant to go.
fn client(dns: &Dns, server: SocketAddr) -> (GuardedClient, Receiver<SocketAddr>) {
    let (sender, dialled) = channel();
    let sender = Mutex::new(sender);
    let route = move |address| {
        sender.lock().unwrap().send(address).unwrap();
        server
    };
    let ca = Certificate::from_der(&TLS.authority);
    let roots = RootCerts::new_with_certs(&[ca]);
    let client = GuardedClient::with(dns.clone(), Box::new(route), roots);
    (client, dialled)
}

/// What a client makes of `answer`, from a server that passes every check.
fn fetch(answer: &str) -> Result<String, GuardError> {
    let (server, _requests) = serve(&[answer]);
    let (client, _dialled) = client(&Dns::new(&[PUBLIC]), server);
    let body = client.get("https://pictures.example/a.png", &LIMITS)?;
    Ok(String::from_utf8(body).unwrap())
}

// BoardIconsSSRFAndNonceFramingTests
#[test]
fn every_reserved_range_is_refused() {
    let blocked = [
        "0.0.0.0",
        "0.1.2.3",
        "10.0.0.1",
        "100.64.0.1",
        "100.127.255.254",
        "127.0.0.1",
        "169.254.169.254",
        "172.16.0.1",
        "172.31.255.255",
        "192.0.0.1",
        "192.0.2.1",
        "192.168.1.1",
        "198.18.0.1",
        "198.51.100.1",
        "203.0.113.1",
        "224.0.0.1",
        "240.0.0.1",
        "255.255.255.255",
        "::",
        "::1",
        "::ffff:127.0.0.1",
        "::ffff:169.254.169.254",
        "::ffff:93.184.216.34",
        "64:ff9b::127.0.0.1",
        "fc00::1",
        "fd12:3456:789a::1",
        "fe80::1",
        "ff02::1",
        "2001:db8::1",
        "2001::1",
        "2002:7f00:0001::1",
        "::ffff:0:127.0.0.1",
    ];
    for address in blocked {
        assert!(!is_public(address.parse().unwrap()), "{address}");
    }
    let allowed = [
        "93.184.216.34",
        "1.1.1.1",
        "8.8.8.8",
        "100.63.255.255",
        "172.32.0.1",
        "2606:2800:220:1:248:1893:25c8:1946",
        "2001:4860:4860::8888",
    ];
    for address in allowed {
        assert!(is_public(address.parse().unwrap()), "{address}");
    }
}

#[test]
fn only_plain_https_addresses_are_requested() {
    let check = |raw| guarded_url(raw).map(|_| ());
    assert_eq!(
        check("http://example.com/icon.png"),
        Err(GuardError::NotHttps)
    );
    assert_eq!(check("file:///etc/passwd"), Err(GuardError::NotHttps));
    assert_eq!(check("icon.png"), Err(GuardError::NotHttps));
    assert_eq!(
        check("https://user:pass@example.com/icon.png"),
        Err(GuardError::Credentials)
    );
    assert_eq!(
        check("https://example.com:8443/icon.png"),
        Err(GuardError::Port)
    );
    assert_eq!(check("https://example.com/icon.png"), Ok(()));
    assert_eq!(check(" https://example.com:443/icon.png\n"), Ok(()));
}

#[test]
fn a_private_address_in_the_url_is_refused_without_a_lookup() {
    let dns = Dns::new(&[PUBLIC]);
    let (client, dialled) = client(&dns, "127.0.0.1:1".parse().unwrap());
    for host in [
        "127.0.0.1",
        "169.254.169.254",
        "10.0.0.1",
        "[::1]",
        "[::ffff:127.0.0.1]",
        // Other spellings of 127.0.0.1.
        "2130706433",
        "0x7f.1",
        "0177.0.0.1",
    ] {
        let refused = client.get(&format!("https://{host}/icon.png"), &LIMITS);
        assert!(matches!(refused, Err(GuardError::Private(_))), "{host}");
    }
    assert!(dns.asked.lock().unwrap().is_empty());
    assert!(dialled.try_recv().is_err());
}

#[test]
fn a_host_with_any_private_address_is_refused_before_connecting() {
    for addresses in [
        &["10.0.0.1"][..],
        &["::1"],
        &["::ffff:10.0.0.1"],
        &[PUBLIC, "169.254.169.254"],
    ] {
        let (client, dialled) = client(&Dns::new(addresses), "127.0.0.1:1".parse().unwrap());
        let refused = client.get("https://rebind.example/icon.png", &LIMITS);
        assert!(
            matches!(refused, Err(GuardError::Private(_))),
            "{refused:?}"
        );
        assert!(dialled.try_recv().is_err(), "{addresses:?}");
    }
}

#[test]
fn the_connection_goes_to_the_address_that_was_checked_under_the_original_name() {
    let (server, requests) =
        serve(&["HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: 4\r\n\r\nicon"]);
    let dns = Dns::new(&[PUBLIC]);
    let (client, dialled) = client(&dns, server);
    let body = client.get("https://pictures.example/a.png?size=2#top", &LIMITS);
    assert_eq!(body.as_deref(), Ok(&b"icon"[..]));
    assert_eq!(*dns.asked.lock().unwrap(), ["pictures.example"], "once");
    let dialled: Vec<_> = dialled.try_iter().collect();
    assert_eq!(dialled, [format!("{PUBLIC}:443").parse().unwrap()]);
    let request = requests.recv().unwrap();
    assert_eq!(request.server_name.as_deref(), Some("pictures.example"));
    let head = request.head.to_lowercase();
    assert!(head.starts_with("get /a.png?size=2 http/1.1\r\n"), "{head}");
    assert!(head.contains("\r\nhost: pictures.example\r\n"), "{head}");
}

#[test]
fn a_certificate_for_another_name_is_refused() {
    let (server, requests) = serve(&["HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nicon"]);
    let (client, _dialled) = client(&Dns::new(&[PUBLIC]), server);
    let refused = client.get("https://other.example/a.png", &LIMITS);
    assert!(
        matches!(refused, Err(GuardError::Http(HttpError::Tls(_)))),
        "{refused:?}"
    );
    assert_eq!(requests.recv().unwrap().head, "", "nothing was sent");
}

#[test]
fn a_certificate_nobody_vouches_for_is_refused() {
    let (server, _requests) = serve(&["HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nicon"]);
    let route = move |_| server;
    let client = GuardedClient::with(
        Dns::new(&[PUBLIC]),
        Box::new(route),
        RootCerts::PlatformVerifier,
    );
    let refused = client.get("https://pictures.example/a.png", &LIMITS);
    assert!(
        matches!(refused, Err(GuardError::Http(HttpError::Tls(_)))),
        "{refused:?}"
    );
}

#[test]
fn redirects_bad_lengths_and_oversized_bodies_are_refused() {
    assert_eq!(
        fetch("HTTP/1.1 302 Found\r\nLocation: https://169.254.169.254/\r\n\r\n"),
        Err(GuardError::Redirect(302))
    );
    let too_large = Err(GuardError::Http(HttpError::TooLarge { limit: 64 }));
    assert_eq!(
        fetch("HTTP/1.1 200 OK\r\nContent-Length: 9999999\r\n\r\n"),
        too_large
    );
    let long = "x".repeat(65);
    assert_eq!(fetch(&format!("HTTP/1.1 200 OK\r\n\r\n{long}")), too_large);
    let chunked = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n";
    assert_eq!(
        fetch(&format!("{chunked}41\r\n{long}\r\n0\r\n\r\n")),
        too_large
    );
    assert_eq!(
        fetch(&format!("{chunked}5\r\nhello\r\n0\r\n\r\n")).as_deref(),
        Ok("hello")
    );
    for broken in [
        format!("{chunked}1\r\na\r\n7fffffffffffffff\r\n"),
        format!("{chunked}5\r\nhello\r\n"),
        "HTTP/1.1 200 OK\r\nContent-Length: -5\r\n\r\n".to_owned(),
        "HTTP/1.1 200 OK\r\nContent-Length: 50\r\n\r\nshort".to_owned(),
        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_owned(),
        "nonsense\r\n\r\n".to_owned(),
    ] {
        assert!(fetch(&broken).is_err(), "{broken}");
    }
}

#[test]
fn a_page_is_not_a_picture() {
    let of = |kind| {
        fetch(&format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: 2\r\n\r\nok"
        ))
    };
    assert_eq!(
        of("text/html"),
        Err(GuardError::ContentType("text/html".to_owned()))
    );
    assert_eq!(of("Image/PNG").as_deref(), Ok("ok"));
    assert_eq!(of("application/octet-stream").as_deref(), Ok("ok"));
}

#[test]
fn every_redirect_is_checked_like_the_first_address() {
    let limits = Limits {
        max_redirects: 1,
        ..LIMITS
    };
    let to = |place: &str| {
        format!("HTTP/1.1 302 Found\r\nLocation: {place}\r\nContent-Length: 0\r\n\r\n")
    };
    let run = |first: &str, second: &str| {
        let (server, _requests) = serve(&[first, second]);
        let (client, _dialled) = client(&Dns::new(&[PUBLIC]), server);
        client.get("https://pictures.example/a.png", &limits)
    };
    let picture = "HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nicon";
    assert_eq!(run(&to("/b.png"), picture).as_deref(), Ok(&b"icon"[..]));
    assert_eq!(
        run(&to("https://127.0.0.1/b.png"), picture),
        Err(GuardError::Private(Ipv4Addr::LOCALHOST.into()))
    );
    assert_eq!(
        run(&to("http://pictures.example/b.png"), picture),
        Err(GuardError::NotHttps)
    );
    assert_eq!(
        run(&to("/b.png"), &to("/c.png")),
        Err(GuardError::Redirect(302))
    );
}
