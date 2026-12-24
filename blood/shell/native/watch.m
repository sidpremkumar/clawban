// Whether the main loop goes round, and where its thread is when it doesn't. The first function is for the thread to be watched, which
// is the main one; the rest is for the one thread that watches it.
#import "shell.h"
#include <dlfcn.h>
#include <mach/mach.h>
#include <pthread.h>
#include <stdatomic.h>
#include <time.h>

static struct { thread_t thread; uintptr_t low, high; } g_watched;
// When the loop last came by, on a clock that stands still while the Mac sleeps. 0 before its first pass and while it waits: then
// there is nothing it doesn't get to.
static _Atomic uint64_t g_passed;
static atomic_bool g_seen;

static uint64_t now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW); }

void shell_watch_begin(void) {
    if (g_watched.thread) return;
    pthread_t me = pthread_self();
    g_watched.high = (uintptr_t)pthread_get_stackaddr_np(me);
    g_watched.low = g_watched.high - pthread_get_stacksize_np(me);
    g_watched.thread = pthread_mach_thread_np(me);
    CFRunLoopObserverRef each = CFRunLoopObserverCreateWithHandler(NULL, kCFRunLoopAllActivities, true, 0, ^(CFRunLoopObserverRef o, CFRunLoopActivity at) {
        (void)o;
        bool waits = at == kCFRunLoopBeforeWaiting;
        if (waits) atomic_store_explicit(&g_seen, shell_any_seen(), memory_order_relaxed);
        atomic_store_explicit(&g_passed, waits ? 0 : now(), memory_order_relaxed);
    });
    CFRunLoopAddObserver(CFRunLoopGetCurrent(), each, kCFRunLoopCommonModes);
    CFRelease(each);
}

uint64_t shell_watch_silent_ms(void) {
    uint64_t passed = atomic_load_explicit(&g_passed, memory_order_relaxed), at = now();
    return passed && at > passed ? (at - passed) / 1000000 : 0;
}

// 1 while someone could see a window when the loop last waited.
uint64_t shell_watch_seen(void) { return atomic_load_explicit(&g_seen, memory_order_relaxed); }

// 1 while the display is off. A Mac that sleeps wakes for a moment now and then with it off, and the window in front counts as seen then.
uint64_t shell_watch_dark(void) { return CGDisplayIsAsleep(CGMainDisplayID()) != 0; }

// Where the watched thread is, innermost first, as addresses in the code. Between suspend and resume nothing may allocate, take a lock
// or write a log: the thread may hold the very lock. So this only reads registers and the thread's own stack, within its bounds.
uint64_t shell_watch_stack(uint64_t *out, size_t most) {
    if (!g_watched.thread || !most || thread_suspend(g_watched.thread) != KERN_SUCCESS) return 0;
    size_t n = 0;
#if __arm64__
    // Addresses in Apple's own code may be signed in their upper bits.
    enum : uint64_t { PLACE = (1ull << 47) - 1 };
    arm_thread_state64_t is;
    mach_msg_type_number_t size = ARM_THREAD_STATE64_COUNT;
    if (thread_get_state(g_watched.thread, ARM_THREAD_STATE64, (thread_state_t)&is, &size) == KERN_SUCCESS) {
        out[n++] = arm_thread_state64_get_pc(is) & PLACE;
        uintptr_t frame = arm_thread_state64_get_fp(is);
        while (n < most && frame >= g_watched.low && frame + 16 <= g_watched.high && frame % 8 == 0) {
            const uint64_t *at = (const uint64_t *)frame;
            if (!(at[1] & PLACE)) break;
            out[n++] = at[1] & PLACE;
            // Callers lie higher up. Anything else is no frame, and could go round for ever.
            if (at[0] <= frame) break;
            frame = at[0];
        }
    }
#endif
    thread_resume(g_watched.thread);
    return n;
}

// `clawban +0x1a2b mac.run_window`: the binary's name without its folder, how far into it, and the function if it is known.
uint64_t shell_watch_place(uint64_t at, uint8_t *out, size_t most) {
    Dl_info is;
    if (!dladdr((void *)at, &is) || !is.dli_fname) return (uint64_t)snprintf((char *)out, most, "?");
    const char *name = strrchr(is.dli_fname, '/');
    int n = snprintf((char *)out, most, "%s +0x%llx%s%s", name ? name + 1 : is.dli_fname, at - (uint64_t)is.dli_fbase, is.dli_sname ? " " : "", is.dli_sname ?: "");
    return n < 0 ? 0 : MIN((uint64_t)n, most - 1);
}
