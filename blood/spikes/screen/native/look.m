// macOS's Increase Contrast setting, which Blood 0.0.19 doesn't read.
#import "screen.h"

static bool g_contrast, g_pretend;

static void read_it(void) { g_contrast = g_pretend || NSWorkspace.sharedWorkspace.accessibilityDisplayShouldIncreaseContrast; }

// For the test driver: as if the user had changed the setting, up to macOS's own notice of it.
void screen_look_pretend(bool on) {
    g_pretend = on;
    [NSWorkspace.sharedWorkspace.notificationCenter
        postNotificationName:NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification object:NSWorkspace.sharedWorkspace];
}

void screen_look_watch(void) {
    read_it();
    [NSWorkspace.sharedWorkspace.notificationCenter addObserverForName:NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification
        object:nil queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *n) {
        (void)n;
        read_it();
        screen_wake();
    }];
}

uint64_t screen_look_contrast(void) { return g_contrast; }
