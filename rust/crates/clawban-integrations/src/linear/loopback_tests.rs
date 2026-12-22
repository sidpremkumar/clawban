use std::net::Shutdown;
use std::thread::JoinHandle;

use super::*;
use crate::linear::fixtures::TestClock;

const PATIENCE: Duration = Duration::from_secs(300);

type Waiting = JoinHandle<Result<Redacted<String>, OAuthError>>;

/// Listens for state "xyz" on another thread.
fn listen() -> (SocketAddr, Waiting) {
    let listener = Loopback::bind().unwrap();
    let address = listener.address();
    let state = Redacted::new("xyz".to_owned());
    let wait = move || listener.wait(&state, &*TestClock::still(), PATIENCE);
    (address, thread::spawn(wait))
}

fn get(address: SocketAddr, target: &str) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    write!(stream, "GET {target} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    let mut page = String::new();
    stream.read_to_string(&mut page).unwrap();
    page
}

// testLoopbackReceiverReadsTheRedirect
#[test]
fn it_reads_the_redirect_on_a_port_of_this_machine_only() {
    let listener = Loopback::bind().unwrap();
    let address = listener.address();
    assert_eq!(address.ip(), Ipv4Addr::LOCALHOST);
    assert_ne!(address.port(), 0);
    assert_ne!(Loopback::bind().unwrap().address().port(), address.port());
    assert_eq!(listener.redirect(), format!("http://{address}/callback"));
    drop(listener);

    let (address, waiting) = listen();
    let page = get(address, "/callback?code=abc&state=xyz");
    assert!(page.contains("Signed in to Linear"), "{page}");
    assert_eq!(waiting.join().unwrap().unwrap().expose(), "abc");
}

#[test]
fn a_wrong_state_is_rejected() {
    for target in [
        "/callback?code=abc&state=other",
        "/callback?code=abc",
        "/callback?error=access_denied&state=other",
        "/elsewhere?code=abc&state=xyz",
    ] {
        let (address, waiting) = listen();
        let page = get(address, target);
        assert!(!page.contains("Signed in"), "{page}");
        assert_eq!(
            waiting.join().unwrap(),
            Err(OAuthError::Mismatch),
            "{target}"
        );
    }
}

#[test]
fn a_second_request_is_refused() {
    let (address, waiting) = listen();
    get(address, "/callback?code=abc&state=xyz");
    assert!(waiting.join().unwrap().is_ok());
    assert!(TcpStream::connect(address).is_err());
}

#[test]
fn a_redirect_after_the_timeout_is_refused() {
    let listener = Loopback::bind().unwrap();
    let address = listener.address();
    // Already there when time runs out, and still too late.
    let mut early = TcpStream::connect(address).unwrap();
    write!(early, "GET /callback?code=abc&state=xyz HTTP/1.1\r\n\r\n").unwrap();
    let state = Redacted::new("xyz".to_owned());
    let clock = TestClock::stepping(PATIENCE);
    let late = listener.wait(&state, &*clock, PATIENCE);
    assert_eq!(late, Err(OAuthError::TimedOut));
    assert!(TcpStream::connect(address).is_err());
}

#[test]
fn a_connection_that_says_nothing_is_not_the_request() {
    let (address, waiting) = listen();
    let _idle = TcpStream::connect(address).unwrap();
    let gone = TcpStream::connect(address).unwrap();
    gone.shutdown(Shutdown::Both).unwrap();
    let mut slow = TcpStream::connect(address).unwrap();
    write!(slow, "GET /callback?code=abc").unwrap();
    slow.flush().unwrap();
    thread::sleep(POLL * 3);
    write!(slow, "&state=xyz HTTP/1.1\r\n\r\n").unwrap();
    assert_eq!(waiting.join().unwrap().unwrap().expose(), "abc");
}

#[test]
fn the_users_no_is_passed_on() {
    let (address, waiting) = listen();
    let target = "/callback?error=access_denied&error_description=You+said+no.&state=xyz";
    assert!(get(address, target).contains("didn't finish"));
    let refused = OAuthError::Refused("You said no".to_owned());
    assert_eq!(waiting.join().unwrap(), Err(refused));
}
