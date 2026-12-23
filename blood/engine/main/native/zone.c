// How far the Mac's own time is ahead of UTC at a moment, both in seconds. macOS looks each time whether the user changed the zone.
#include <stdint.h>
#include <time.h>

int64_t engine_main_zone(int64_t at) {
    time_t then = (time_t)at;
    struct tm local;
    return localtime_r(&then, &local) == NULL ? 0 : (int64_t)local.tm_gmtoff;
}
