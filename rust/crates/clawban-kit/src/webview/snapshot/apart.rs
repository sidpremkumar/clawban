//! Draws a page for a thread that waits for the picture. WebKit works on the main thread; the page's queries are
//! answered on threads of their own, so neither waits for the other.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Weak;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_foundation::NSOperationQueue;

use super::super::canvas_html;
use super::{Job, Picture, Request, SnapshotError, SnapshotSize, take};
use crate::theme::Palette;

/// A query's answer as JSON, or why there is none.
pub type Asked = Result<String, String>;

/// Answers a page's query by its name and time, on a thread of its own.
pub type Answers = Arc<dyn Fn(&str, &str) -> Asked + Send + Sync>;

/// Longer than a drawing takes at most, for a main thread that is busy.
const PATIENCE: Duration = Duration::from_secs(60);

/// A canvas to draw.
#[derive(Clone, Debug)]
pub struct Drawing {
    pub html: String,
    pub palette: Palette,
    /// The live board, as JSON.
    pub board: String,
    pub size: SnapshotSize,
}

enum Say {
    Asks {
        id: u32,
        name: String,
        range: String,
    },
    Done(Box<Result<Picture, SnapshotError>>),
}

thread_local! {
    /// The drawings under way, by number. Only the main thread has any.
    static JOBS: RefCell<HashMap<u64, Weak<Job>>> = RefCell::default();
}

/// Runs `act` on the main thread, soon.
fn on_main(act: impl FnOnce(MainThreadMarker) + Send + 'static) {
    let act = Mutex::new(Some(act));
    let block = RcBlock::new(move || {
        let act = act.lock().ok().and_then(|mut act| act.take());
        if let (Some(act), Some(main)) = (act, MainThreadMarker::new()) {
            act(main);
        }
    });
    // SAFETY: what the block holds may move to another thread, and the main queue runs it once.
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

/// Draws a canvas with its live board, and with what `ask` answers to the queries it makes by name and time. Blocks for
/// a second or more, so never call it on the main thread, which draws.
pub fn draw(drawing: Drawing, ask: Answers) -> Result<Picture, SnapshotError> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if MainThreadMarker::new().is_some() {
        let why = "it was asked for on the thread that draws it";
        return Err(SnapshotError::DrawFailed(why.to_owned()));
    }
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let (say, said) = mpsc::channel();
    on_main(move |main| {
        let request = Request {
            document: canvas_html::document(&drawing.html, &drawing.palette),
            board: Some(drawing.board),
            background: drawing.palette.column,
            size: drawing.size,
        };
        let asks = say.clone();
        let on_query = move |_: &_, id, name, range| {
            let _ = asks.send(Say::Asks { id, name, range });
        };
        let job = take(main, request, Box::new(on_query), move |picture| {
            JOBS.with_borrow_mut(|jobs| jobs.remove(&number));
            let _ = say.send(Say::Done(Box::new(picture)));
        });
        JOBS.with_borrow_mut(|jobs| jobs.insert(number, job));
    });
    loop {
        match said.recv_timeout(PATIENCE) {
            Ok(Say::Done(picture)) => return *picture,
            Ok(Say::Asks { id, name, range }) => {
                let ask = Arc::clone(&ask);
                thread::spawn(move || {
                    let answer = ask(&name, &range);
                    on_main(move |_| {
                        let job = JOBS.with_borrow(|jobs| jobs.get(&number)?.upgrade());
                        if let Some(job) = job {
                            job.answer(id, &answer);
                        }
                    });
                });
            }
            Err(RecvTimeoutError::Timeout) => return Err(SnapshotError::TimedOut),
            Err(RecvTimeoutError::Disconnected) => {
                return Err(SnapshotError::DrawFailed("the app is closing".to_owned()));
            }
        }
    }
}
