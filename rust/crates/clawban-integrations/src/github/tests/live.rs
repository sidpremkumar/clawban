//! Against GitHub itself, with the login of whoever runs it:
//! `cargo test -p clawban-integrations -- --ignored github_live`.

use super::*;
use crate::github::pr;
use crate::process::SystemRunner;

#[test]
#[ignore = "needs the network and a signed-in gh"]
fn github_live_lists_open_prs() {
    let client = Client::new(Arc::new(SystemRunner::new()), Arc::new(SystemClock));
    let listed = pr::open_prs(&client, &repo("sidpremkumar/clawban")).unwrap();
    assert!(!listed.is_cut);
    for pr in &listed.items {
        assert_eq!(pr.state, PrState::Open);
        assert_eq!(pr_id(&pr.url).number, pr.number);
        assert!(pr.head_sha.is_some());
    }
    println!("{} open pull requests", listed.items.len());
}
