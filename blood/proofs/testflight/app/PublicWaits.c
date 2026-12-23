// Blood's runtime sleeps and wakes threads with __ulock_wait and __ulock_wake, which Apple doesn't publish. The app has
// its own functions with those names, so the linker takes these and imports only Apple's public ones (iOS 17.4 and later).
// check-waits.py fails the build when Blood asks for an operation that isn't handled here.
#include <errno.h>
#include <os/os_sync_wait_on_address.h>
#include <stdint.h>
#include <stdlib.h>

#pragma GCC visibility push(hidden) // Keeps the two names out of the finished program.

enum { COMPARE_AND_WAIT = 1, WAKE_ALL = 0x100, RETURN_ERRNO = 0x01000000 };

int __ulock_wait(uint32_t operation, void *address, uint64_t value, uint32_t microseconds) {
    if (operation != (COMPARE_AND_WAIT | RETURN_ERRNO)) abort();
    int waiting = microseconds
        ? os_sync_wait_on_address_with_timeout(address, value, 4, OS_SYNC_WAIT_ON_ADDRESS_NONE, OS_CLOCK_MACH_ABSOLUTE_TIME, microseconds * 1000ull)
        : os_sync_wait_on_address(address, value, 4, OS_SYNC_WAIT_ON_ADDRESS_NONE);
    return waiting < 0 ? -errno : waiting;
}

int __ulock_wake(uint32_t operation, void *address, uint64_t value) {
    (void)value;
    if ((operation & ~WAKE_ALL) != (COMPARE_AND_WAIT | RETURN_ERRNO)) abort();
    int woken = operation & WAKE_ALL ? os_sync_wake_by_address_all(address, 4, OS_SYNC_WAKE_BY_ADDRESS_NONE)
                                     : os_sync_wake_by_address_any(address, 4, OS_SYNC_WAKE_BY_ADDRESS_NONE);
    return woken < 0 ? -errno : 0;
}
