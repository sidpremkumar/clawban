use rune::{Env, Key, KeyEvent};

use super::*;

/// The window at a scene, without a screen.
macro_rules! open {
    ($scene:literal) => {{
        let mut rt = crate::window::app().headless_runtime((900.0, 600.0), Env::new(true, 1.0));
        let (_, scene) = PANE.scenes.iter().find(|s| s.0 == $scene).unwrap();
        scene(&mut rt.state);
        rt.frame(0.0);
        rt
    }};
}

macro_rules! press {
    ($rt:ident, $key:expr) => {{
        let (x, y) = $rt.find($key).unwrap_or_else(|| panic!("no {}", $key));
        $rt.pointer_down(x, y);
        $rt.pointer_up(x, y);
        $rt.frame(1.0);
    }};
}

fn pane(w: &Workbench) -> &GithubPane {
    w.states.get().unwrap()
}

#[test]
fn a_press_shows_a_pull_requests_files_and_proof() {
    let mut rt = open!("github/list");
    for number in [41, 38, 36, 35, 34] {
        assert!(rt.find(&format!("pr-{number}")).is_some(), "#{number}");
    }
    press!(rt, "pr-41");
    assert!(rt.find("docs/export.png").is_some());
    let shown = pane(&rt.state).selected.as_ref().unwrap();
    assert!(shown.proof_text.as_ref().unwrap().contains("312 points"));
    press!(rt, "pr-38");
    let shown = pane(&rt.state).selected.as_ref().unwrap();
    assert_eq!((shown.number, &shown.proof_text), (38, &None));
}

#[test]
fn a_typed_repo_is_shown_on_return() {
    let mut rt = open!("github/list");
    press!(rt, "repo");
    rt.key(KeyEvent::from(Key::Text("x".to_owned())));
    rt.key(KeyEvent::from(Key::Enter));
    rt.frame(2.0);
    assert!(pane(&rt.state).field.text.contains('x'));
    assert!(matches!(
        pane(&rt.state).list,
        Load::Done(Err(GhError::NotFound))
    ));
    assert!(rt.find("empty-state").is_some());
}

#[test]
fn what_is_no_repo_is_not_asked_for() {
    let mut rt = open!("github/list");
    let state = rt.state.states.get_mut::<GithubPane>().unwrap();
    state.field = TextEdit::new("trailhead");
    let asked = state.asked;
    press!(rt, "show");
    assert!(rt.find("hint").is_some());
    assert_eq!(pane(&rt.state).asked, asked);
}

#[test]
fn every_failure_says_what_to_do_next() {
    let titles = |scene: &str| {
        let mut w = Workbench::new(None);
        let (_, open) = PANE.scenes.iter().find(|s| s.0 == scene).unwrap();
        open(&mut w);
        let Load::Done(Err(error)) = &pane(&w).list else {
            panic!("{scene} shows a list");
        };
        explain(error)
    };
    let expected = [
        ("not-installed", "isn't installed", "brew install gh"),
        ("not-logged-in", "isn't signed in", "gh auth login"),
        ("rate-limited", "rate limit", "after 12:10 UTC"),
        ("not-found", "No such repository", "Check its name"),
        ("offline", "couldn't answer", "error connecting"),
    ];
    for (scene, title, next) in expected {
        let shown = titles(&format!("github/{scene}"));
        assert!(shown.0.contains(title), "{shown:?}");
        assert!(shown.1.contains(next), "{shown:?}");
    }
}

#[test]
fn a_failure_is_an_empty_state_with_a_retry() {
    let mut rt = open!("github/not-logged-in");
    assert!(rt.find("empty-title").is_some());
    let asked = pane(&rt.state).asked;
    press!(rt, "retry");
    assert_eq!(pane(&rt.state).asked, asked + 1);
}
