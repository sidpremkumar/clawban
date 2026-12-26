// Loads the Sparkle in this bundle and prints its version, or the whole error. It starts no updater and no NSApplication.
#import <Foundation/Foundation.h>
#include <dlfcn.h>
#include <stdio.h>

int32_t trial_loads(void) {
    @autoreleasepool {
        NSBundle *sparkle = [NSBundle bundleWithURL:[NSBundle.mainBundle.privateFrameworksURL URLByAppendingPathComponent:@"Sparkle.framework"]];
        NSError *error = nil;
        if (![sparkle loadAndReturnError:&error]) {
            printf("NOT LOADED %s\n", error.debugDescription.UTF8String ?: "no such bundle");
            if (!dlopen(sparkle.executablePath.fileSystemRepresentation ?: "", RTLD_NOW)) printf("dlopen: %s\n", dlerror());
            return 1;
        }
        Dl_info from = {0};
        Class updater = NSClassFromString(@"SPUUpdater");
        if (!updater || dladdr((__bridge const void *)updater, &from) == 0) { printf("LOADED, but it has no SPUUpdater\n"); return 1; }
        printf("LOADED Sparkle %s from %s\n", [[sparkle objectForInfoDictionaryKey:@"CFBundleShortVersionString"] UTF8String], from.dli_fname);
        return 0;
    }
}
