// Test only. Plays `play.txt` of the app's folder into its own window from inside, and keeps the app in the background: it
// never takes the user's keyboard, pointer or front window. Each start plays one part, up to a line with `---`.
//   type WORDS · click X Y · wait MS · done NAME (makes a file of that name) · quit
#import <AppKit/AppKit.h>
#import <objc/runtime.h>

static NSString *g_folder;

static void nothing(id self, SEL which, BOOL flag) { (void)self, (void)which, (void)flag; }
static void to_the_back(NSWindow *self, SEL which, id sender) { (void)which; [self orderBack:sender]; }

static void run(NSString *line) {
    NSArray<NSString *> *words = [line componentsSeparatedByString:@" "];
    NSString *rest = [line substringFromIndex:MIN(line.length, words[0].length + 1)];
    double x = words.count > 1 ? words[1].doubleValue : 0, y = words.count > 2 ? words[2].doubleValue : 0;
    if ([words[0] isEqual:@"wait"]) { usleep((useconds_t)(x * 1000)); return; }
    dispatch_sync(dispatch_get_main_queue(), ^{
        NSWindow *window = nil;
        for (NSWindow *one in NSApp.windows) if ([one.title isEqual:@"Crash trial"]) window = one;
        if ([words[0] isEqual:@"type"]) for (NSUInteger i = 0; i < rest.length; i++) {
            NSString *one = [rest substringWithRange:NSMakeRange(i, 1)];
            [window sendEvent:[NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint modifierFlags:0 timestamp:0
                windowNumber:window.windowNumber context:nil characters:one charactersIgnoringModifiers:one isARepeat:NO keyCode:0]];
        }
        if ([words[0] isEqual:@"click"]) for (NSNumber *type in @[@(NSEventTypeMouseMoved), @(NSEventTypeLeftMouseDown), @(NSEventTypeLeftMouseUp)])
            [NSApp postEvent:[NSEvent mouseEventWithType:type.unsignedIntegerValue location:NSMakePoint(x, NSHeight(window.contentView.bounds) - y)
                modifierFlags:0 timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:window.windowNumber context:nil
                eventNumber:0 clickCount:1 pressure:1] atStart:NO];
        if ([words[0] isEqual:@"done"]) [@(getpid()).stringValue writeToFile:[g_folder stringByAppendingPathComponent:rest] atomically:YES encoding:NSUTF8StringEncoding error:NULL];
        if ([words[0] isEqual:@"quit"]) [NSApp terminate:nil];
    });
}

__attribute__((constructor)) static void start(int argc, char **argv) {
    if (argc != 2) return;
    @autoreleasepool {
        g_folder = @(argv[1]);
        NSString *file = [g_folder stringByAppendingPathComponent:@"play.txt"];
        NSString *all = [NSString stringWithContentsOfFile:file encoding:NSUTF8StringEncoding error:NULL];
        if (!all) return;
        NSRange end = [all rangeOfString:@"---\n"];
        NSString *part = end.length ? [all substringToIndex:end.location] : all;
        [(end.length ? [all substringFromIndex:NSMaxRange(end)] : @"wait 0\n") writeToFile:file atomically:YES encoding:NSUTF8StringEncoding error:NULL];
        method_setImplementation(class_getInstanceMethod(NSApplication.class, @selector(activateIgnoringOtherApps:)), (IMP)nothing);
        method_setImplementation(class_getInstanceMethod(NSWindow.class, @selector(makeKeyAndOrderFront:)), (IMP)to_the_back);
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
            usleep(1500000);
            for (NSString *line in [part componentsSeparatedByString:@"\n"]) if (line.length) run(line);
        });
    }
}
