//! The names of repos and pull requests, from several Swift files.

use crate::pr::ids::{PrId, RepoId};

#[test]
fn key_from_link_and_shorthand() {
    let read = |text| PrId::parse(text).map(|id| id.to_string());
    let link = read("https://github.com/acme/web/pull/42");
    assert_eq!(link.as_deref(), Some("acme/web#42"));
    assert_eq!(
        PrId::parse("acme/web#7").unwrap().url(),
        "https://github.com/acme/web/pull/7"
    );
    assert_eq!(read("web#7"), None, "no owner to read from");
    assert_eq!(read("https://github.com/acme/web/tree/main"), None);
}

#[test]
fn a_pull_request_link_names_its_repo() {
    let id = PrId::parse("https://github.com/acme/web/pull/25292").unwrap();
    assert_eq!((id.repo.owner(), id.repo.name()), ("acme", "web"));
    assert_eq!(id.number, 25292);
    assert_eq!(PrId::parse("https://github.com/acme/web"), None);
}

#[test]
fn remote_parsing_rejects_crafted_urls() {
    let read = |address| RepoId::from_remote(address).map(|r| r.to_string());
    for (address, expected) in [
        ("https://github.com/demo/trailhead.git", "demo/trailhead"),
        ("git@github.com:acme/web-app.git", "acme/web-app"),
        ("ssh://git@github.com:22/acme/web-app.git", "acme/web-app"),
        ("https://github.com/demo/trailhead\n", "demo/trailhead"),
    ] {
        assert_eq!(read(address).as_deref(), Some(expected));
    }
    for crafted in [
        "https://github.com/evil/repo\"){mutation}.git",
        "ssh://evil.com/github.com:owner/repo.git",
        "git@github.com:bad owner/repo.git",
        "https://gitlab.com/owner/repo.git",
        "https://github.com/owner/repo/extra",
        "https://github.com/owner/..",
        "",
    ] {
        assert_eq!(read(crafted), None, "{crafted}");
    }
}
