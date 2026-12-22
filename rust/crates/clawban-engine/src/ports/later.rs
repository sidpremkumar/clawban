//! Work that is done beside what asked for it, such as reading a file while the window goes on.

/// Something to do once.
pub type Work = Box<dyn FnOnce() + Send>;

/// Does work without holding up who asks.
pub trait Later: Send + Sync {
    fn run(&self, work: Work);
}

/// Each on a thread of its own.
pub struct OnThread;

impl Later for OnThread {
    fn run(&self, work: Work) {
        // Without a thread it is never done, and nothing else would work either.
        let thread = std::thread::Builder::new().name("clawban-page".to_owned());
        drop(thread.spawn(work));
    }
}

/// At once, where nothing tells who asked that it was done since: in tests, and in runs without a window.
pub struct AtOnce;

impl Later for AtOnce {
    fn run(&self, work: Work) {
        work();
    }
}
