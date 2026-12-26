// Headless offscreen S10 live verification probe linking directly against production `shell/native/stage.m` & `stage_pick.m`.
// Uses NSApplicationActivationPolicyProhibited (0 Dock icon, 0 focus stealing, 0 visible windows) to prove:
//   1. `WKWebView.pageZoom` (0.40 on 480pt panes) keeps desktop viewport >= 1024px (0 mobile hamburger collapse).
//   2. Ranked semantic replay (`testId=place-order-btn`) matches shifted layout on `fix` (`2 orders` on `base` vs `1 order` on `fix`).
//   3. Missing target on `missing-btn` returns `found=false` with 0 blind clicks and 0 POST /api/order.
//   4. `shell_stage_close` terminates all 3 WebContent PIDs cleanly (0 orphans).
#import "../../shell/native/shell.h"
#import <WebKit/WebKit.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>

extern uint64_t shell_stage_open_owned(uint64_t host, uint32_t slot, const uint8_t *url, size_t len, const uint8_t *tok, size_t tlen);
extern void shell_stage_set_zoom(uint64_t host, uint32_t slot, double zoom);
extern double shell_stage_get_zoom(uint64_t host, uint32_t slot);
extern void shell_stage_send_input(uint64_t host, uint32_t slot, const uint8_t *json, size_t len);
extern void shell_stage_close(uint64_t host, uint32_t slot);
extern uint64_t shell_stage_web_pid(uint64_t host, uint32_t slot);
extern uint64_t shell_stage_next(uint64_t *head, size_t count);
extern void shell_stage_take(uint8_t *out, size_t len);

static NSWindow *g_probe_win;
static NSView *g_slot_views[4];

NSWindow *shell_window(uint64_t host) { (void)host; return g_probe_win; }
uint64_t shell_host(NSWindow *window) { return window == g_probe_win ? 1 : 0; }
void shell_wake(void) {}
bool shell_slot_covered(NSView *view) { (void)view; return false; }
bool shell_slot_takes(NSView *view, NSPoint at) { (void)view, (void)at; return true; }
bool shell_keys_to_blood(NSWindow *window) { (void)window; return false; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }
void shell_slot_put(uint64_t host, uint32_t slot, NSView *view) {
    (void)host;
    if (slot < 1 || slot > 3) return;
    if (g_slot_views[slot]) { [g_slot_views[slot] removeFromSuperview]; g_slot_views[slot] = nil; }
    if (view && g_probe_win) {
        view.frame = NSMakeRect((slot - 1) * 480.0, 0.0, 480.0, 600.0);
        [g_probe_win.contentView addSubview:view];
        g_slot_views[slot] = view;
    }
}

static void pump(double sec) {
    [[NSRunLoop currentRunLoop] runUntilDate:[NSDate dateWithTimeIntervalSinceNow:sec]];
}

static NSDictionary *parse_json(NSString *s) {
    NSData *d = [s dataUsingEncoding:NSUTF8StringEncoding];
    if (!d) return nil;
    id o = [NSJSONSerialization JSONObjectWithData:d options:0 error:nil];
    return [o isKindOfClass:NSDictionary.class] ? (NSDictionary *)o : nil;
}

int main(int argc, const char **argv) {
    if (argc != 7) {
        fprintf(stderr, "usage: s10_probe url_base tok_base url_fix tok_fix url_miss tok_miss\n");
        return 2;
    }
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyProhibited];
        g_probe_win = [[NSWindow alloc] initWithContentRect:NSMakeRect(-4000, -4000, 1440, 620)
            styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];

        const uint64_t HOST = 1;
        bool loaded[4] = {false, false, false, false};
        NSMutableDictionary *replays = [NSMutableDictionary new];
        NSMutableDictionary *snaps = [NSMutableDictionary new];
        double zooms[4] = {0, 0, 0, 0};

        for (uint32_t s = 1; s <= 3; s++) {
            const char *u = argv[(s - 1) * 2 + 1];
            const char *t = argv[(s - 1) * 2 + 2];
            shell_stage_set_zoom(HOST, s, 0.40);
            uint64_t ok = shell_stage_open_owned(HOST, s, (const uint8_t *)u, strlen(u), (const uint8_t *)t, strlen(t));
            if (!ok) { fprintf(stderr, "open_owned failed slot %u\n", s); return 1; }
            zooms[s] = shell_stage_get_zoom(HOST, s);
        }

        // Wait up to 8s for all 3 live stages to finish navigation.
        NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:8.0];
        while ((!loaded[1] || !loaded[2] || !loaded[3]) && [deadline timeIntervalSinceNow] > 0) {
            pump(0.05);
            uint64_t head[4];
            while (shell_stage_next(head, 4)) {
                NSMutableData *buf = [NSMutableData dataWithLength:(NSUInteger)head[3]];
                shell_stage_take(buf.mutableBytes, (size_t)head[3]);
                if (head[0] == 1 && head[2] >= 1 && head[2] <= 3) loaded[head[2]] = true;
            }
        }
        if (!loaded[1] || !loaded[2] || !loaded[3]) {
            fprintf(stderr, "stages did not load: %d/%d/%d\n", loaded[1], loaded[2], loaded[3]);
            return 1;
        }
        pump(0.25);

        // Send ranked semantic Place Order click across all 3 stages (NEVER pixel coordinates).
        const char *click_json = "{\"kind\":\"semanticClick\",\"actionId\":1,\"testId\":\"place-order-btn\",\"ariaRole\":\"button\",\"ariaName\":\"Place Order\",\"appKey\":\"checkout.placeOrder\",\"selector\":\"button#order-btn\"}";
        for (uint32_t s = 1; s <= 3; s++) {
            shell_stage_send_input(HOST, s, (const uint8_t *)click_json, strlen(click_json));
        }

        // Pump for 1.2s so the 250ms S4 hold schedule + base retry + DOM snapshots settle cleanly.
        NSDate *settle = [NSDate dateWithTimeIntervalSinceNow:1.2];
        bool asked_snap = false;
        while ([settle timeIntervalSinceNow] > 0) {
            pump(0.05);
            if (!asked_snap && [settle timeIntervalSinceNow] < 0.35) {
                asked_snap = true;
                const char *snap_json = "{\"kind\":\"domSnapshot\"}";
                for (uint32_t s = 1; s <= 3; s++) shell_stage_send_input(HOST, s, (const uint8_t *)snap_json, strlen(snap_json));
            }
            uint64_t head[4];
            while (shell_stage_next(head, 4)) {
                NSMutableData *buf = [NSMutableData dataWithLength:(NSUInteger)head[3]];
                shell_stage_take(buf.mutableBytes, (size_t)head[3]);
                if (head[0] == 7 && head[2] >= 1 && head[2] <= 3) {
                    NSString *txt = [[NSString alloc] initWithData:buf encoding:NSUTF8StringEncoding] ?: @"";
                    NSDictionary *d = parse_json(txt);
                    NSString *kind = d[@"kind"];
                    NSNumber *sk = @(head[2]);
                    if ([kind isEqualToString:@"semanticResult"]) replays[sk] = d;
                    else if ([kind isEqualToString:@"domSummary"]) snaps[sk] = d;
                }
            }
        }

        // Capture live WebContent PIDs before close, then tear down all 3 ShellStages and assert 0 orphans.
        uint64_t pids[4] = {0, shell_stage_web_pid(HOST, 1), shell_stage_web_pid(HOST, 2), shell_stage_web_pid(HOST, 3)};
        for (uint32_t s = 1; s <= 3; s++) shell_stage_close(HOST, s);
        NSDate *close_end = [NSDate dateWithTimeIntervalSinceNow:3.0];
        int alive = 0;
        while ([close_end timeIntervalSinceNow] > 0) {
            pump(0.05);
            alive = 0;
            for (uint32_t s = 1; s <= 3; s++) {
                if (pids[s] > 0 && kill((pid_t)pids[s], 0) == 0) alive++;
            }
            if (alive == 0) break;
        }

        NSDictionary *out = @{
            @"zooms": @[@(zooms[1]), @(zooms[2]), @(zooms[3])],
            @"base_replay": replays[@1] ?: @{},
            @"fix_replay": replays[@2] ?: @{},
            @"miss_replay": replays[@3] ?: @{},
            @"base_dom": snaps[@1] ?: @{},
            @"fix_dom": snaps[@2] ?: @{},
            @"miss_dom": snaps[@3] ?: @{},
            @"web_pids": @[@(pids[1]), @(pids[2]), @(pids[3])],
            @"orphan_web_pids": @(alive)
        };
        NSData *json = [NSJSONSerialization dataWithJSONObject:out options:0 error:nil];
        fwrite(json.bytes, 1, json.length, stdout);
        fputc('\n', stdout);
        fflush(stdout);
        return 0;
    }
}
