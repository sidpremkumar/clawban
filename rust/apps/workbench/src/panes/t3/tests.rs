use rune::Env;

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

fn pane(w: &Workbench) -> &T3Pane {
    w.states.get().unwrap()
}

#[test]
fn the_sample_passes_the_check_and_lists_its_threads() {
    let rt = open!("t3");
    let Load::Done(Ok(overview)) = &pane(&rt.state).overview else {
        panic!("no threads");
    };
    assert_eq!(overview.threads.len(), 9);
    assert!(is_up(overview.server));
    let maps = &overview
        .threads
        .iter()
        .find(|t| t.id.as_str() == "thread-maps");
    let about = about(maps.unwrap(), overview);
    assert_eq!(about, "3m ago · sample/offline-maps · Trailhead");
    for key in ["schema", "server", "count", "thread-elevation"] {
        assert!(rt.find(key).is_some(), "{key}");
    }
}

#[test]
fn a_press_opens_a_thread_with_its_transcript_and_its_question() {
    let mut rt = open!("t3");
    press!(rt, "thread-maps");
    assert!(rt.find("request-item-maps-8").is_some());
    assert!(rt.find("question-limit").is_some());
    let selected = pane(&rt.state).selected.as_ref().unwrap();
    let Load::Done(Ok(opened)) = &selected.opened else {
        panic!("not opened");
    };
    assert_eq!((opened.items.len(), opened.requests.len()), (8, 1));
}

#[test]
fn every_failure_says_what_to_do_next() {
    let said = |sample| match T3Pane::sample(sample).overview {
        Load::Done(Err(trouble)) => explain(&trouble),
        _ => panic!("{sample:?} shows threads"),
    };
    let expected = [
        (Sample::NotInstalled, "isn't installed", "Install T3 Code"),
        (Sample::NoDatabase, "no database", "start a thread"),
        (
            Sample::Drifted,
            "can't read this T3",
            "the column completed_at of",
        ),
        (Sample::Drifted, "can't read this T3", "needs an update"),
    ];
    for (sample, title, next) in expected {
        let shown = said(sample);
        assert!(shown.0.contains(title), "{shown:?}");
        assert!(shown.1.contains(next), "{shown:?}");
    }
}

#[test]
fn a_failure_is_an_empty_state_with_a_retry() {
    let mut rt = open!("schema-drift");
    assert!(rt.find("empty-title").is_some() && rt.find("schema").is_some());
    press!(rt, "retry");
    assert_eq!(pane(&rt.state).asked, 1);
    assert!(rt.find("empty-title").is_some());
}

#[test]
fn threads_stay_readable_while_the_server_is_down() {
    let mut rt = open!("t3/server-down");
    assert!(rt.find("empty-title").is_some());
    press!(rt, "thread-elevation");
    assert!(rt.find("detail-title").is_some());
}
