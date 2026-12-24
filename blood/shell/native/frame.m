// The order in which frames reach the screen.
#import "shell.h"
#include <time.h>
#include <unistd.h>

// Blood sends a frame off by itself, but shows it at once with the native views when one of them moves or Blood's front view
// comes or goes. Core Animation would put a frame that is still on its way over that one, and the older picture would stay. So the
// loop lets the last frame out first. That is a matter of the GPU alone: a hidden window or a display that sleeps can't hold it up.
// 0 if the GPU took too long; then the loop has to show the new frame once more.
uint64_t shell_frame_out(uint64_t host) {
    enum { MOST_NS = 10000000, LOOK_US = 250 };
    uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    while (blood_ui_gpu_fence(host, 0)) {
        if (clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - start > MOST_NS) return 0;
        usleep(LOOK_US);
    }
    return 1;
}
