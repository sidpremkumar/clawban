//! A runner for tests and demos: it records what was asked for and answers from a function.

use std::sync::{Mutex, PoisonError};

use super::{Invocation, Output, ProcessError, ProcessRunner};

type Answer = dyn Fn(&Invocation) -> Result<Output, ProcessError> + Send + Sync;

/// Starts nothing. Each call is recorded, then answered by the function it was made with.
pub struct FakeRunner {
    answer: Box<Answer>,
    calls: Mutex<Vec<Invocation>>,
}

impl FakeRunner {
    /// Answers every call with `answer`.
    pub fn new(
        answer: impl Fn(&Invocation) -> Result<Output, ProcessError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            answer: Box::new(answer),
            calls: Mutex::default(),
        }
    }

    /// Gives every call the same answer, such as a recorded response.
    pub fn always(answer: Result<Output, ProcessError>) -> Self {
        Self::new(move |_| answer.clone())
    }

    /// The calls so far, oldest first.
    pub fn calls(&self) -> Vec<Invocation> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl ProcessRunner for FakeRunner {
    fn run(&self, invocation: &Invocation) -> Result<Output, ProcessError> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(invocation.clone());
        (self.answer)(invocation)
    }
}
