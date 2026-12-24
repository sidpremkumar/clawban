// Faults in native code, for the table in the README.
#import <Foundation/Foundation.h>

void crash_native_read(void) { *(volatile int *)8 = 1; }
void crash_native_throw(void) { [NSException raise:NSRangeException format:@"%@", @"a secret-looking message"]; }
void crash_native_abort(void) { abort(); }
