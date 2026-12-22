//! The main thread as the diagnostics see it: whether it answers, where it is stuck, and how long it works at a time.
//! The C functions are declared here, as nothing else needs them.

use std::cell::Cell;
use std::ffi::{CStr, c_char, c_int, c_ulong, c_void};
use std::path::Path;
use std::ptr;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use clawban_domain::time::Clock;

/// How many frames of a stack are kept.
const MOST_FRAMES: usize = 128;
const SUCCESS: c_int = 0;

/// The registers a stack walk starts from: `ARM_THREAD_STATE64` with x0 to x28, fp, lr, sp, pc and the flags, or
/// `x86_THREAD_STATE64` from rax on.
#[cfg(target_arch = "aarch64")]
mod registers {
    pub const FLAVOR: i32 = 6;
    pub const COUNT: usize = 34;
    pub const FRAME: usize = 29;
    pub const LINK: Option<usize> = Some(30);
    pub const PROGRAM: usize = 32;
}
#[cfg(target_arch = "x86_64")]
mod registers {
    pub const FLAVOR: i32 = 4;
    pub const COUNT: usize = 21;
    pub const FRAME: usize = 6;
    pub const LINK: Option<usize> = None;
    pub const PROGRAM: usize = 16;
}

#[repr(C)]
struct DlInfo {
    file: *const c_char,
    base: *mut c_void,
    symbol: *const c_char,
    address: *mut c_void,
}

#[repr(C)]
struct ObserverContext {
    version: isize,
    info: *mut c_void,
    retain: *const c_void,
    release: *const c_void,
    describe: *const c_void,
}

type Observed = extern "C" fn(*mut c_void, c_ulong, *mut c_void);

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopCommonModes: *const c_void;

    fn CFRunLoopGetMain() -> *mut c_void;
    fn CFRunLoopObserverCreate(
        allocator: *const c_void,
        activities: c_ulong,
        repeats: u8,
        order: isize,
        callout: Observed,
        context: *mut ObserverContext,
    ) -> *mut c_void;
    fn CFRunLoopAddObserver(run_loop: *mut c_void, observer: *mut c_void, mode: *const c_void);
    fn CFRunLoopObserverInvalidate(observer: *mut c_void);
    fn CFRelease(object: *const c_void);
}

unsafe extern "C" {
    static _dispatch_main_q: c_void;

    fn dispatch_async_f(
        queue: *const c_void,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
    fn mach_thread_self() -> u32;
    fn thread_suspend(thread: u32) -> c_int;
    fn thread_resume(thread: u32) -> c_int;
    fn thread_get_state(thread: u32, flavor: c_int, state: *mut u32, count: *mut u32) -> c_int;
    fn pthread_self() -> *mut c_void;
    fn pthread_get_stackaddr_np(thread: *mut c_void) -> *mut c_void;
    fn pthread_get_stacksize_np(thread: *mut c_void) -> usize;
    fn dladdr(address: *const c_void, info: *mut DlInfo) -> c_int;
    fn clock_gettime_nsec_np(clock: c_int) -> u64;
}

/// How long this thread has worked so far.
pub fn cpu_time() -> Duration {
    const THIS_THREAD: c_int = 16;
    // SAFETY: it takes any clock and only returns a number.
    Duration::from_nanos(unsafe { clock_gettime_nsec_np(THIS_THREAD) })
}

/// Runs `job` on the main thread once it gets to it.
pub fn on_main(job: Box<dyn FnOnce() + Send>) {
    extern "C" fn run(job: *mut c_void) {
        // SAFETY: `on_main` made this pointer from a box, and the queue hands it over once.
        let job = unsafe { Box::from_raw(job.cast::<Box<dyn FnOnce() + Send>>()) };
        job();
    }
    let job = Box::into_raw(Box::new(job)).cast();
    // SAFETY: the main queue is always there, and `run` takes the box back.
    unsafe { dispatch_async_f(&raw const _dispatch_main_q, job, run) };
}

/// A thread whose stack can be read from another one.
#[derive(Clone, Debug)]
pub struct Thread {
    port: u32,
    /// The lowest and the highest address of its stack.
    stack: (usize, usize),
}

impl Thread {
    /// The one that calls this. It has to outlive every use, as the main thread does.
    pub fn this() -> Self {
        // SAFETY: these ask about the calling thread and have nothing to hand in.
        let (port, top, size) = unsafe {
            let me = pthread_self();
            (
                mach_thread_self(),
                pthread_get_stackaddr_np(me) as usize,
                pthread_get_stacksize_np(me),
            )
        };
        Self {
            port,
            stack: (top.saturating_sub(size), top),
        }
    }

    /// Where it is right now, innermost first. Empty when macOS doesn't say. Not for the thread itself, which would stop
    /// for good.
    pub fn stack(&self) -> Vec<String> {
        let mut frames = [0; MOST_FRAMES];
        let count = self.frames(&mut frames);
        let found = frames.iter().take(count).enumerate();
        found.map(|(index, at)| describe(index, *at)).collect()
    }

    /// Stops the thread just long enough to follow its frame pointers. Until it goes on nothing here allocates or takes
    /// a lock: the thread may hold the one of the allocator.
    fn frames(&self, found: &mut [usize; MOST_FRAMES]) -> usize {
        // SAFETY: the port is the thread's own, and it is resumed below on every way out.
        if unsafe { thread_suspend(self.port) } != SUCCESS {
            return 0;
        }
        let count = self.walk(found);
        // SAFETY: it was suspended above.
        unsafe { thread_resume(self.port) };
        count
    }

    fn walk(&self, found: &mut [usize; MOST_FRAMES]) -> usize {
        let mut registers = [0_u64; registers::COUNT];
        // In 32 bit words, two to a register.
        let mut words = registers::COUNT as u32 * 2;
        let state = registers.as_mut_ptr().cast();
        // SAFETY: `registers` has room for `words` words, which is how many this kind of state has.
        let asked =
            unsafe { thread_get_state(self.port, registers::FLAVOR, state, &raw mut words) };
        if asked != SUCCESS {
            return 0;
        }
        let register = |index: usize| registers.get(index).map_or(0, |value| *value as usize);
        let mut count = 0;
        let mut keep = |address: usize| {
            let Some(place) = found.get_mut(count) else {
                return false;
            };
            *place = address;
            count += 1;
            true
        };
        keep(code(register(registers::PROGRAM)));
        if let Some(link) = registers::LINK
            .map(|link| code(register(link)))
            .filter(|at| *at != 0)
        {
            keep(link);
        }
        // At a frame is the caller's frame, and after it where the caller goes on. They lie higher and higher up.
        let mut frame = register(registers::FRAME);
        let (low, high) = self.stack;
        while frame >= low && frame.saturating_add(16) <= high && frame.is_multiple_of(8) {
            // SAFETY: both words are inside the thread's stack, which is mapped, and the thread stands still.
            let [caller, back] = unsafe { ptr::read(frame as *const [usize; 2]) };
            let back = code(back);
            if back == 0 || !keep(back) || caller <= frame {
                break;
            }
            frame = caller;
        }
        count
    }
}

/// An address in the code, without the bits arm64e signs it with.
const fn code(address: usize) -> usize {
    if cfg!(target_arch = "aarch64") {
        address & 0x000F_FFFF_FFFF
    } else {
        address
    }
}

/// The file an address is in, how far into it, and the function by it, if the file names that. With the first two, `atos`
/// and the build's symbols name the rest.
fn describe(index: usize, address: usize) -> String {
    let mut info = DlInfo {
        file: ptr::null(),
        base: ptr::null_mut(),
        symbol: ptr::null(),
        address: ptr::null_mut(),
    };
    // SAFETY: it takes any address, and `info` is there to be written.
    if unsafe { dladdr(address as *const c_void, &raw mut info) } == 0 {
        return format!("{index:2}  ??? {address:#x}");
    }
    let file = text(info.file);
    let file = Path::new(&file)
        .file_name()
        .map(|name| name.to_string_lossy());
    let file = file.as_deref().unwrap_or("???");
    let into = address.saturating_sub(info.base as usize);
    let mut line = format!("{index:2}  {file} +{into:#x}");
    if !info.symbol.is_null() {
        let after = address.saturating_sub(info.address as usize);
        line.push_str(&format!("  {} +{after}", text(info.symbol)));
    }
    line
}

fn text(name: *const c_char) -> String {
    if name.is_null() {
        return String::new();
    }
    // SAFETY: `dladdr` gives a string of a loaded file, which ends in a zero and stays while the file is loaded.
    unsafe { CStr::from_ptr(name) }
        .to_string_lossy()
        .into_owned()
}

/// What the main thread's run loop did last.
struct Seen {
    clock: Arc<dyn Clock>,
    woke: Cell<Duration>,
    rested: Cell<Duration>,
    rested_at: Cell<Option<Instant>>,
}

/// Follows the main thread's run loop: when a turn of it starts, and when it has nothing more to do. Until it is dropped.
pub struct Turns {
    observer: *mut c_void,
    seen: Rc<Seen>,
}

const ENTERS: c_ulong = 1;
const GOES_TO_SLEEP: c_ulong = 1 << 5;
const WAKES: c_ulong = 1 << 6;

extern "C" fn turned(_: *mut c_void, activity: c_ulong, seen: *mut c_void) {
    // SAFETY: `Turns` keeps what this points to until after the observer is gone, and both live on the main thread.
    let seen = unsafe { &*seen.cast::<Seen>() };
    let worked = cpu_time();
    if activity == GOES_TO_SLEEP {
        seen.rested.set(worked);
        if seen.rested_at.get().is_none() {
            seen.rested_at.set(Some(seen.clock.instant()));
        }
    } else {
        seen.woke.set(worked);
    }
}

impl Turns {
    /// Call it on the main thread, whose run loop it follows.
    pub fn follow(clock: Arc<dyn Clock>) -> Self {
        let now = cpu_time();
        let seen = Rc::new(Seen {
            clock,
            woke: Cell::new(now),
            rested: Cell::new(now),
            rested_at: Cell::new(None),
        });
        let mut context = ObserverContext {
            version: 0,
            info: Rc::as_ptr(&seen).cast_mut().cast(),
            retain: ptr::null(),
            release: ptr::null(),
            describe: ptr::null(),
        };
        // Last of all, so the drawing at the end of a turn counts too.
        let order = isize::MAX;
        // SAFETY: the context is copied, and what it points to stays until `drop` has taken the observer away.
        let observer = unsafe {
            let activities = ENTERS | GOES_TO_SLEEP | WAKES;
            let context = &raw mut context;
            let made = CFRunLoopObserverCreate(ptr::null(), activities, 1, order, turned, context);
            if !made.is_null() {
                CFRunLoopAddObserver(CFRunLoopGetMain(), made, kCFRunLoopCommonModes);
            }
            made
        };
        Self { observer, seen }
    }

    /// How long the thread had worked when this turn started.
    pub fn woke(&self) -> Duration {
        self.seen.woke.get()
    }

    /// Forgets when it last had nothing to do, so the next time is known.
    pub fn restart(&self) {
        self.seen.rested_at.set(None);
        self.seen.rested.set(cpu_time());
    }

    /// The first moment since [`Self::restart`] it had nothing to do.
    pub fn first_rest(&self) -> Option<Instant> {
        self.seen.rested_at.get()
    }

    /// How long it had worked the last time it had nothing to do.
    pub fn worked(&self) -> Duration {
        self.seen.rested.get()
    }
}

impl Drop for Turns {
    fn drop(&mut self) {
        if !self.observer.is_null() {
            // SAFETY: `follow` made it, and nobody else has it.
            unsafe {
                CFRunLoopObserverInvalidate(self.observer);
                CFRelease(self.observer);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::hint::black_box;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::channel;

    use super::*;

    #[inline(never)]
    fn stuck_here(is_over: &AtomicBool) {
        while !is_over.load(Ordering::Relaxed) {
            black_box(cpu_time());
        }
        black_box(is_over);
    }

    #[test]
    fn the_stack_of_a_busy_thread_says_where_it_is() {
        let is_over = Arc::new(AtomicBool::new(false));
        let (tell, told) = channel();
        let busy = std::thread::spawn({
            let is_over = Arc::clone(&is_over);
            move || {
                tell.send(Thread::this()).unwrap();
                stuck_here(&is_over);
            }
        });
        let thread = told.recv().unwrap();
        let is_found = |stack: &[String]| stack.iter().any(|line| line.contains("stuck_here"));
        // It may still be on its way there.
        let looks = std::iter::repeat_with(|| {
            std::thread::sleep(Duration::from_millis(5));
            thread.stack()
        });
        let found = looks.take(200).find(|stack| is_found(stack));
        is_over.store(true, Ordering::Relaxed);
        busy.join().unwrap();
        let stack = found.unwrap_or_else(|| panic!("never seen there; now {:?}", thread.stack()));
        assert!(stack.len() > 3, "{stack:?}");
        assert!(stack[0].starts_with(" 0  "), "{stack:?}");
        assert!(
            stack.iter().all(|line| !line.contains('/')),
            "no folders: {stack:?}"
        );
    }

    #[test]
    fn reading_a_stack_again_and_again_always_returns() {
        let is_over = Arc::new(AtomicBool::new(false));
        let (tell, told) = channel();
        let busy = std::thread::spawn({
            let is_over = Arc::clone(&is_over);
            move || {
                tell.send(Thread::this()).unwrap();
                // Often inside the allocator, whose lock a reader must not want.
                while !is_over.load(Ordering::Relaxed) {
                    black_box(vec![0_u8; 4096]);
                }
            }
        });
        let thread = told.recv().unwrap();
        let (done, is_done) = channel();
        std::thread::spawn(move || {
            let read = (0..500).filter(|_| !thread.stack().is_empty()).count();
            done.send(read)
        });
        let read = is_done.recv_timeout(Duration::from_secs(30));
        is_over.store(true, Ordering::Relaxed);
        assert_eq!(read, Ok(500));
        busy.join().unwrap();
    }

    #[test]
    fn only_a_threads_own_work_counts() {
        let start = cpu_time();
        std::thread::sleep(Duration::from_millis(60));
        assert!(
            cpu_time() - start < Duration::from_millis(50),
            "sleeping is no work"
        );
        let start = cpu_time();
        let mut sum = 0_u64;
        while cpu_time() - start < Duration::from_millis(5) {
            sum = black_box(sum + 1);
        }
        assert!(sum > 0);
    }
}
