use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Mutex;
use std::thread;

use super::*;
use crate::http::fake::{FakeHttp, response};
use crate::linear::fixtures::{Saved, TestClock, at, now, sign_in as signed_in};

fn form(request: &Request) -> HashMap<String, String> {
    let text = request.text();
    let pairs = url::form_urlencoded::parse(text.as_bytes());
    pairs.into_owned().collect()
}

/// Plays Linear's sign-in server.
fn server() -> Arc<FakeHttp> {
    FakeHttp::new(|request| {
        let body = match request.url.path() {
            "/register" => r#"{"client_id":"client-9"}"#,
            _ => r#"{"access_token":"fresh","token_type":"Bearer","expires_in":3600}"#,
        };
        Ok(response(200, body))
    })
}

/// Opens an address as a browser would, and returns the page.
fn visit(url: &str) -> std::io::Result<String> {
    let rest = url.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_once('/').unwrap();
    let mut stream = TcpStream::connect(host)?;
    write!(stream, "GET /{path} HTTP/1.1\r\nHost: {host}\r\n\r\n")?;
    let mut page = String::new();
    stream.read_to_string(&mut page)?;
    Ok(page)
}

#[test]
fn signing_in_trades_the_browsers_code_for_tokens() {
    let http = server();
    let consent = Mutex::new(None);
    let page = Mutex::new(None);
    let tokens = sign_in(&*http, &*TestClock::still(), &|url| {
        let sent: HashMap<_, _> = url.query_pairs().into_owned().collect();
        let back = format!(
            "{}?code=abc%2B1&state={}",
            sent["redirect_uri"], sent["state"]
        );
        *page.lock().unwrap() = Some(thread::spawn(move || visit(&back).unwrap()));
        *consent.lock().unwrap() = Some((url.clone(), sent));
    })
    .unwrap();
    assert_eq!(tokens.access.expose(), "fresh");
    assert_eq!(tokens.expires_at, Some(now() + Span::hours(1)));
    let page = page.into_inner().unwrap().unwrap().join().unwrap();
    assert!(page.contains("Signed in to Linear"), "{page}");

    let (url, consent) = consent.into_inner().unwrap().unwrap();
    assert!(
        url.as_str()
            .starts_with("https://mcp.linear.app/authorize?")
    );
    assert_eq!(consent["client_id"], "client-9");
    assert_eq!(consent["code_challenge_method"], "S256");
    assert_eq!(consent["resource"], RESOURCE);
    assert!(consent["redirect_uri"].starts_with("http://127.0.0.1:"));

    let [register, trade] = &http.requests()[..] else {
        panic!()
    };
    let registered = register.sent_json();
    assert_eq!(registered["redirect_uris"][0], consent["redirect_uri"]);
    assert_eq!(registered["token_endpoint_auth_method"], "none");
    let trade = form(trade);
    assert_eq!(trade["grant_type"], "authorization_code");
    assert_eq!(trade["code"], "abc+1");
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(&trade["code_verifier"]));
    assert_eq!(consent["code_challenge"], challenge);
    // 48 and 16 random bytes.
    assert_eq!(
        (trade["code_verifier"].len(), consent["state"].len()),
        (64, 22)
    );
}

#[test]
fn a_server_that_wont_register_clawban_says_why() {
    let nobody = |_: &Url| panic!("no browser without a client");
    let ask = |status, body: &str| {
        sign_in(
            &*FakeHttp::always(status, body),
            &*TestClock::still(),
            &nobody,
        )
        .unwrap_err()
        .to_string()
    };
    assert_eq!(
        ask(
            400,
            r#"{"error":"invalid","error_description":"Not today."}"#
        ),
        "Linear sign-in failed: Not today."
    );
    assert_eq!(ask(404, "<html>"), "Linear sign-in failed: HTTP 404.");
    assert_eq!(ask(502, ""), "Linear's sign-in server returned HTTP 502.");
}

fn session(http: Arc<FakeHttp>, access: &str, lasts: Span, saved: &Saved) -> Session {
    let secrets = signed_in(access, lasts);
    Session::new(&secrets, http, TestClock::still(), saved.callback()).unwrap()
}

// testExpiredTokenIsRefreshedFirstAndSaved
#[test]
fn an_expired_token_is_refreshed_and_saved() {
    let (http, saved) = (server(), Saved::default());
    let session = session(http.clone(), "stale", Span::seconds(-10), &saved);
    assert_eq!(session.access(None).unwrap().expose(), "fresh");
    assert_eq!(session.access(None).unwrap().expose(), "fresh");
    assert_eq!(http.paths(), ["/token"]);
    let sent = form(&http.requests()[0]);
    assert_eq!(sent["grant_type"], "refresh_token");
    assert_eq!(sent["refresh_token"], "refresh-1");
    assert_eq!(sent["client_id"], "client-1");
    // The reply had no refresh token: the old one is kept.
    let kept = r#"{"accessToken":"fresh","refreshToken":"refresh-1","expiresAt":"2026-12-10T13:00:00Z","clientID":"client-1"}"#;
    assert_eq!(saved.all(), [kept]);
}

#[test]
fn a_token_rejected_twice_at_once_is_refreshed_once() {
    let (http, saved) = (server(), Saved::default());
    let session = session(http.clone(), "revoked", Span::hours(1), &saved);
    let revoked = Redacted::new("revoked".to_owned());
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                let got = session.access(Some(&revoked)).unwrap();
                assert_eq!(got.expose(), "fresh");
            });
        }
    });
    assert_eq!(http.requests().len(), 1);
}

#[test]
fn a_refused_refresh_asks_to_sign_in_again_but_a_broken_server_does_not() {
    let ask = |status, body| {
        let http = FakeHttp::always(status, body);
        session(http, "stale", Span::seconds(-10), &Saved::default()).access(None)
    };
    let refused = ask(400, r#"{"error":"invalid_grant"}"#);
    assert_eq!(refused, Err(OAuthError::Expired));
    assert_eq!(ask(503, ""), Err(OAuthError::Unavailable(503)));
}

// testTokensRoundTripAsJSON
#[test]
fn tokens_round_trip_as_json() {
    let tokens = Tokens {
        access: Redacted::new("a".to_owned()),
        refresh: Some(Redacted::new("r".to_owned())),
        expires_at: Some(at("2027-01-15T08:00:00Z")),
        client_id: "c".to_owned(),
    };
    let saved = tokens.to_saved();
    assert_eq!(Tokens::from_saved(saved.expose()), Some(tokens));
    let bare = Tokens::from_saved(r#"{"accessToken":"a","clientID":"c"}"#).unwrap();
    assert!(!bare.needs_refresh(now()));
    assert_eq!(Tokens::from_saved("oops"), None);
}
