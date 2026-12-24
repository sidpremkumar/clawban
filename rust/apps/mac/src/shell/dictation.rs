//! In-app voice dictation through Hex (`hex dictation start` / `stop --print` / `cancel`).
//!
//! Modal state machine: [`step`] is pure and returns [`Effect`]s that [`AppState`] runs off the UI thread.

use clawban_domain::ids::ThreadId;
use clawban_kit::composer::Draft;
use clawban_kit::theme::Theme;
use clawban_kit::ui::{Button, icons};
use rune::{El, Tx};

use crate::screens::settings::outside::Outside;
use crate::shell::state::AppState;

/// Which composer owns the active dictation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Chat(ThreadId),
    QuickTask,
}

/// Modal state of in-app Hex dictation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    Starting {
        target: Target,
        run: u64,
    },
    Recording {
        target: Target,
        run: u64,
    },
    Transcribing {
        target: Target,
        run: u64,
    },
}

/// Inputs to the dictation state machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Toggle(Target),
    Cancel(Target),
    Started {
        run: u64,
        result: Result<(), String>,
    },
    Stopped {
        run: u64,
        result: Result<String, String>,
    },
}

/// Side effects the caller executes for a state transition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Start(u64),
    StopAndPrint(u64),
    Cancel,
    Insert { target: Target, text: String },
    Warn(String),
}

/// App-owned dictation state and run counter.
#[derive(Clone, Debug, Default)]
pub struct Dictation {
    pub state: State,
    next_run: u64,
}

impl Dictation {
    pub fn apply(&mut self, event: Event) -> Vec<Effect> {
        let prev = std::mem::take(&mut self.state);
        let (next, effects) = step(prev, &mut self.next_run, event);
        self.state = next;
        effects
    }
}

/// Pure transition function for in-app Hex dictation.
pub fn step(state: State, next_run: &mut u64, event: Event) -> (State, Vec<Effect>) {
    match (state, event) {
        (State::Idle, Event::Toggle(target)) => {
            *next_run += 1;
            let run = *next_run;
            (State::Starting { target, run }, vec![Effect::Start(run)])
        }
        (
            State::Starting {
                target: active,
                run,
            },
            Event::Toggle(target),
        ) if active == target => {
            let _ = run;
            (State::Idle, vec![Effect::Cancel])
        }
        (
            State::Recording {
                target: active,
                run,
            },
            Event::Toggle(target),
        ) if active == target => (
            State::Transcribing { target, run },
            vec![Effect::StopAndPrint(run)],
        ),
        (
            State::Starting { target: active, .. } | State::Recording { target: active, .. },
            Event::Cancel(target),
        ) if active == target => (State::Idle, vec![Effect::Cancel]),
        (
            State::Starting {
                target,
                run: active,
            },
            Event::Started { run, result },
        ) if active == run => match result {
            Ok(()) => (State::Recording { target, run }, Vec::new()),
            Err(why) => (State::Idle, vec![Effect::Warn(why)]),
        },
        (
            State::Transcribing {
                target,
                run: active,
            },
            Event::Stopped { run, result },
        ) if active == run => match result {
            Ok(text) => (State::Idle, vec![Effect::Insert { target, text }]),
            Err(why) => (State::Idle, vec![Effect::Warn(why)]),
        },
        (other, _) => (other, Vec::new()),
    }
}

/// Inserts transcribed text into `draft` at the caret, adding a leading space when adjacent to non-whitespace.
pub fn insert_transcript(draft: &mut Draft, transcript: &str) {
    let trimmed = transcript.trim();
    if trimmed.is_empty() {
        return;
    }
    let markdown = draft.markdown();
    let caret = draft.caret().min(markdown.len());
    let needs_space = markdown
        .get(..caret)
        .is_some_and(|before| !before.is_empty() && !before.ends_with(char::is_whitespace));
    if needs_space {
        draft.insert(&format!(" {trimmed}"));
    } else {
        draft.insert(trimmed);
    }
}

/// Dictation controls for a composer. Empty while Hex is disabled in Settings.
pub fn controls(app: &AppState, theme: &Theme, target: Target) -> Vec<El> {
    if !app.settings().hex.enabled {
        return Vec::new();
    }
    match &app.dictation.state {
        State::Idle => {
            let for_press = target;
            vec![
                Button::icon(&icons::MIC, "Dictate with Hex")
                    .key("composer-dictate")
                    .help("Dictate with Hex — click to record, click again to insert")
                    .on_press(move |app: &mut AppState, tx| {
                        app.toggle_dictation(for_press.clone(), tx)
                    })
                    .build(theme),
            ]
        }
        State::Starting { target: active, .. } if *active == target => {
            let for_press = target;
            vec![
                Button::icon(&icons::MIC, "Starting Hex dictation")
                    .key("composer-dictate")
                    .busy(true)
                    .help("Starting Hex dictation… (click to cancel)")
                    .on_press(move |app: &mut AppState, tx| {
                        app.toggle_dictation(for_press.clone(), tx)
                    })
                    .build(theme),
            ]
        }
        State::Recording { target: active, .. } if *active == target => {
            let for_cancel = target.clone();
            let for_stop = target;
            vec![
                Button::icon(&icons::XMARK, "Cancel dictation")
                    .key("composer-dictate-cancel")
                    .help("Cancel Hex dictation and discard audio")
                    .on_press(move |app: &mut AppState, tx| {
                        app.cancel_dictation(for_cancel.clone(), tx)
                    })
                    .build(theme),
                Button::icon(&icons::STOP, "Stop dictation")
                    .key("composer-dictate")
                    .tint(theme.p.red_text)
                    .help("Stop Hex dictation and insert transcript")
                    .on_press(move |app: &mut AppState, tx| {
                        app.toggle_dictation(for_stop.clone(), tx)
                    })
                    .build(theme),
            ]
        }
        State::Transcribing { target: active, .. } if *active == target => {
            vec![
                Button::icon(&icons::MIC, "Transcribing dictation")
                    .key("composer-dictate")
                    .busy(true)
                    .disabled(true)
                    .help("Transcribing with Hex…")
                    .build(theme),
            ]
        }
        State::Starting { .. } | State::Recording { .. } | State::Transcribing { .. } => {
            vec![
                Button::icon(&icons::MIC, "Dictate with Hex")
                    .key("composer-dictate")
                    .disabled(true)
                    .help("Hex dictation is active in another composer")
                    .build(theme),
            ]
        }
    }
}

impl AppState {
    pub fn toggle_dictation(&mut self, target: Target, tx: &mut Tx) {
        let effects = self.dictation.apply(Event::Toggle(target));
        self.run_dictation_effects(effects, tx);
    }

    pub fn cancel_dictation(&mut self, target: Target, tx: &mut Tx) {
        let effects = self.dictation.apply(Event::Cancel(target));
        self.run_dictation_effects(effects, tx);
    }

    fn run_dictation_effects(&mut self, effects: Vec<Effect>, tx: &mut Tx) {
        for effect in effects {
            match effect {
                Effect::Start(run) => {
                    let outside = Outside::of(self);
                    self.in_background(
                        move || outside.start_hex_dictation(),
                        move |app, result, tx| {
                            let next = app.dictation.apply(Event::Started { run, result });
                            app.run_dictation_effects(next, tx);
                        },
                        tx,
                    );
                }
                Effect::StopAndPrint(run) => {
                    let outside = Outside::of(self);
                    self.in_background(
                        move || outside.stop_hex_dictation(),
                        move |app, result, tx| {
                            let next = app.dictation.apply(Event::Stopped { run, result });
                            app.run_dictation_effects(next, tx);
                        },
                        tx,
                    );
                }
                Effect::Cancel => {
                    let outside = Outside::of(self);
                    self.in_background(move || outside.cancel_hex_dictation(), |_, _, _| {}, tx);
                }
                Effect::Insert { target, text } => match target {
                    Target::Chat(thread) => self.insert_chat_dictation(&thread, &text, tx),
                    Target::QuickTask => self.insert_quick_task_dictation(&text, tx),
                },
                Effect::Warn(why) => self.warn(why, tx),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn happy_path_starts_records_transcribes_and_inserts() {
        let mut d = Dictation::default();
        assert_eq!(d.state, State::Idle);

        let effects = d.apply(Event::Toggle(Target::QuickTask));
        assert_eq!(effects, [Effect::Start(1)]);
        assert_eq!(
            d.state,
            State::Starting {
                target: Target::QuickTask,
                run: 1
            }
        );

        let effects = d.apply(Event::Started {
            run: 1,
            result: Ok(()),
        });
        assert!(effects.is_empty());
        assert_eq!(
            d.state,
            State::Recording {
                target: Target::QuickTask,
                run: 1
            }
        );

        let effects = d.apply(Event::Toggle(Target::QuickTask));
        assert_eq!(effects, [Effect::StopAndPrint(1)]);
        assert_eq!(
            d.state,
            State::Transcribing {
                target: Target::QuickTask,
                run: 1
            }
        );

        let effects = d.apply(Event::Stopped {
            run: 1,
            result: Ok("Ship it.".to_owned()),
        });
        assert_eq!(
            effects,
            [Effect::Insert {
                target: Target::QuickTask,
                text: "Ship it.".to_owned(),
            }]
        );
        assert_eq!(d.state, State::Idle);
    }

    #[test]
    fn cancel_and_stale_runs_are_handled_safely() {
        let mut d = Dictation::default();
        let _ = d.apply(Event::Toggle(Target::QuickTask));
        let effects = d.apply(Event::Cancel(Target::QuickTask));
        assert_eq!(effects, [Effect::Cancel]);
        assert_eq!(d.state, State::Idle);

        // Late reply from cancelled run 1 is ignored.
        let stale = d.apply(Event::Started {
            run: 1,
            result: Ok(()),
        });
        assert!(stale.is_empty());
        assert_eq!(d.state, State::Idle);
    }

    #[test]
    fn start_or_stop_errors_reset_to_idle_and_warn() {
        let mut d = Dictation::default();
        let _ = d.apply(Event::Toggle(Target::QuickTask));
        let effects = d.apply(Event::Started {
            run: 1,
            result: Err("Hex isn't running.".to_owned()),
        });
        assert_eq!(effects, [Effect::Warn("Hex isn't running.".to_owned())]);
        assert_eq!(d.state, State::Idle);
    }

    #[test]
    fn insert_transcript_adds_spacing_only_when_needed() {
        let mut draft = Draft::new("");
        insert_transcript(&mut draft, "  First sentence.  ");
        assert_eq!(draft.markdown(), "First sentence.");

        insert_transcript(&mut draft, "Second sentence.");
        assert_eq!(draft.markdown(), "First sentence. Second sentence.");

        draft.insert(" ");
        insert_transcript(&mut draft, "Third.");
        assert_eq!(draft.markdown(), "First sentence. Second sentence. Third.");
    }
}
