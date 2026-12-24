// spinner.m asks Blood's shell for the window. Here it is Rune's, the only wide one.
#import "screen.h"
#import <QuartzCore/QuartzCore.h>

void *blood_mac_nswindow(uint64_t host) {
    for (NSWindow *w in NSApp.windows)
        if (w.frame.size.width > 600) return (__bridge void *)w;
    return NULL;
}

// Rune's Metal layer stands at 1, so the spinner would be behind it.
void measure_spinner_to_front(void) {
    ((__bridge NSWindow *)blood_mac_nswindow(0)).contentView.subviews.lastObject.layer.zPosition = 2;
}
