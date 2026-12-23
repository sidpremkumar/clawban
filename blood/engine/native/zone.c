// How many minutes the clocks here are ahead of UTC at that moment.
#include <stdint.h>
#include <time.h>

int32_t engine_zone_minutes(int64_t seconds) {
    time_t at = (time_t)seconds;
    struct tm here;
    // A program that runs for days hears of another zone only so.
    tzset();
    return localtime_r(&at, &here) == NULL ? 0 : (int32_t)(here.tm_gmtoff / 60);
}
