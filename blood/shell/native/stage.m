// Live web app stages for Clawban Workshop (S1): a separate WKWebView subclass (`ShellStage`) mounted through
// `shell_slot_put` (slots.m), completely air-gapped from `ShellPage` (page.m) and `pick.m`.
// Each stage owns an isolated non-persistent WKWebsiteDataStore, injects DocumentStart network capture in `pageWorld`
// and an isolated `workshop` WKContentWorld for Option X-Ray (suppressed while an editable element has focus).
#import "shell.h"
#import <WebKit/WebKit.h>
#import <objc/message.h>

enum { STAGE_LOADED = 1, STAGE_FAILED, STAGE_NET, STAGE_XRAY, STAGE_CLOSED };
enum { MOST_STAGE_EVENTS = 2000, MOST_STAGE_BYTES = 1 << 20 };

static WKContentWorld *workshop_world(void) { return [WKContentWorld worldWithName:@"workshop"]; }

static NSString *stage_text(const uint8_t *bytes, size_t len) {
    return [[NSString alloc] initWithBytes:bytes length:len encoding:NSUTF8StringEncoding] ?: @"";
}

// Runs in `pageWorld` at DocumentStart (main frame only): records fetch & XHR calls and observes DOM mutations right
// after each response so hovering an updated counter or result maps back to the HTTP request that produced it.
static NSString *const STAGE_NET_JS = @""
"(() => {\n"
"  if (window.__workshopNetInstalled) return;\n"
"  window.__workshopNetInstalled = true;\n"
"  const XRAY_BOX_ID = '__workshop_xray_box';\n"
"  const selFor = (el) => {\n"
"    if (!(el instanceof Element)) return '';\n"
"    if (el.id === XRAY_BOX_ID) return '';\n"
"    const tag = el.tagName.toLowerCase();\n"
"    if (el.id) return tag + '#' + el.id;\n"
"    const tid = el.getAttribute('data-testid');\n"
"    if (tid) return tag + '[data-testid=\"' + tid + '\"]';\n"
"    const nm = el.getAttribute('name');\n"
"    if (nm) return tag + '[name=\"' + nm + '\"]';\n"
"    return tag;\n"
"  };\n"
"  const post = (obj) => {\n"
"    try { window.webkit.messageHandlers.xray.postMessage(JSON.stringify(obj)); } catch (_) {}\n"
"  };\n"
"  let nextId = 1;\n"
"  let lastClick = { selector: '', ts: 0 };\n"
"  const recent = [];\n"
"  document.addEventListener('click', (e) => {\n"
"    const s = selFor(e.target);\n"
"    if (s) lastClick = { selector: s, ts: performance.now() };\n"
"  }, true);\n"
"  const collectTarget = (node, out) => {\n"
"    let el = node instanceof Element ? node : node && node.parentElement;\n"
"    for (let depth = 0; el && depth < 4; depth++, el = el.parentElement) {\n"
"      if (el.id === XRAY_BOX_ID) return;\n"
"      const s = selFor(el);\n"
"      if (s && (depth === 0 || el.id || el.hasAttribute('data-testid'))) out.add(s);\n"
"      if (el === document.body) break;\n"
"    }\n"
"  };\n"
"  const onMutations = (records) => {\n"
"    const now = performance.now();\n"
"    while (recent.length && now - recent[0].ts > 500) recent.shift();\n"
"    if (!recent.length) return;\n"
"    const latest = recent[recent.length - 1];\n"
"    const found = new Set();\n"
"    for (const r of records) {\n"
"      collectTarget(r.target, found);\n"
"      if (r.addedNodes) for (const n of r.addedNodes) collectTarget(n, found);\n"
"    }\n"
"    const fresh = [];\n"
"    for (const s of found) if (!latest.sent.has(s)) { latest.sent.add(s); fresh.push(s); }\n"
"    if (fresh.length) post({ kind: 'attr', id: latest.id, selectors: fresh.slice(0, 16) });\n"
"  };\n"
"  const startObserver = () => {\n"
"    const root = document.documentElement;\n"
"    if (!root || window.__workshopObsStarted) return;\n"
"    window.__workshopObsStarted = true;\n"
"    new MutationObserver(onMutations).observe(root, { childList: true, characterData: true, subtree: true, attributes: true });\n"
"  };\n"
"  if (document.documentElement) startObserver();\n"
"  else document.addEventListener('DOMContentLoaded', startObserver, { once: true });\n"
"  const recordNet = (transport, method, url, status, durationMs, clickSelector, error) => {\n"
"    const id = nextId++;\n"
"    const m = String(method || 'GET').toUpperCase();\n"
"    const u = String(url || '');\n"
"    post({ kind: 'net', id, transport, method: m, url: u, status: status || 0, durationMs: +durationMs.toFixed(2), clickSelector: clickSelector || '', error: error || '' });\n"
"    recent.push({ id, ts: performance.now(), sent: new Set() });\n"
"    if (recent.length > 16) recent.shift();\n"
"  };\n"
"  const origFetch = window.fetch.bind(window);\n"
"  window.fetch = function(input, init) {\n"
"    const t0 = performance.now();\n"
"    const url = typeof input === 'string' ? input : (input && input.url) || '';\n"
"    const method = (init && init.method) || (input && input.method) || 'GET';\n"
"    const clickSel = (t0 - lastClick.ts < 800) ? lastClick.selector : '';\n"
"    return origFetch(input, init).then((res) => {\n"
"      recordNet('fetch', method, url, res.status, performance.now() - t0, clickSel, '');\n"
"      return res;\n"
"    }, (err) => {\n"
"      recordNet('fetch', method, url, 0, performance.now() - t0, clickSel, String(err));\n"
"      throw err;\n"
"    });\n"
"  };\n"
"  const origOpen = XMLHttpRequest.prototype.open;\n"
"  const origSend = XMLHttpRequest.prototype.send;\n"
"  XMLHttpRequest.prototype.open = function(method, url) {\n"
"    this.__workshopXhr = { method: String(method || 'GET').toUpperCase(), url: String(url || '') };\n"
"    return origOpen.apply(this, arguments);\n"
"  };\n"
"  XMLHttpRequest.prototype.send = function() {\n"
"    const meta = this.__workshopXhr || { method: 'GET', url: '' };\n"
"    const t0 = performance.now();\n"
"    const clickSel = (t0 - lastClick.ts < 800) ? lastClick.selector : '';\n"
"    this.addEventListener('loadend', () => {\n"
"      recordNet('xhr', meta.method, meta.url, this.status, performance.now() - t0, clickSel, this.status === 0 ? 'network error' : '');\n"
"    });\n"
"    return origSend.apply(this, arguments);\n"
"  };\n"
"})();\n";

// Runs in the isolated `workshop` WKContentWorld so page scripts cannot tamper with it.
// Suppresses Option X-Ray whenever an editable DOM element has focus (input, textarea, select, [contenteditable]).
static NSString *const STAGE_XRAY_JS = @""
"(() => {\n"
"  if (window.__workshopWorldInstalled) return;\n"
"  window.__workshopWorldInstalled = true;\n"
"  const BOX_ID = '__workshop_xray_box';\n"
"  const post = (obj) => {\n"
"    try { window.webkit.messageHandlers.ours.postMessage(JSON.stringify(obj)); } catch (_) {}\n"
"  };\n"
"  const isEditable = (el) => {\n"
"    if (!(el instanceof Element)) return false;\n"
"    const tag = el.tagName;\n"
"    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return true;\n"
"    if (el.isContentEditable) return true;\n"
"    return Boolean(el.closest && el.closest('[contenteditable]:not([contenteditable=\"false\"])'));\n"
"  };\n"
"  const selFor = (el) => {\n"
"    if (!(el instanceof Element) || el.id === BOX_ID) return '';\n"
"    const tag = el.tagName.toLowerCase();\n"
"    if (el.id) return tag + '#' + el.id;\n"
"    const tid = el.getAttribute('data-testid');\n"
"    if (tid) return tag + '[data-testid=\"' + tid + '\"]';\n"
"    const nm = el.getAttribute('name');\n"
"    if (nm) return tag + '[name=\"' + nm + '\"]';\n"
"    const cls = typeof el.className === 'string' ? el.className.trim().split(/\\s+/).filter(Boolean)[0] : '';\n"
"    return cls ? tag + '.' + cls : tag;\n"
"  };\n"
"  const chainFor = (el) => {\n"
"    const out = [];\n"
"    for (let cur = el; cur instanceof Element && out.length < 8; cur = cur.parentElement) {\n"
"      const s = selFor(cur);\n"
"      if (s && !out.includes(s)) out.push(s);\n"
"      if (cur === document.body) break;\n"
"    }\n"
"    return out;\n"
"  };\n"
"  let box = null;\n"
"  const ensureBox = () => {\n"
"    if (box && box.isConnected) return box;\n"
"    if (!document.documentElement) return null;\n"
"    box = document.createElement('div');\n"
"    box.id = BOX_ID;\n"
"    box.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483647;border:2px solid #5c85ff;background:rgba(92,133,255,0.14);border-radius:4px;display:none;box-sizing:border-box;';\n"
"    document.documentElement.appendChild(box);\n"
"    return box;\n"
"  };\n"
"  let lastSent = '';\n"
"  const sendOnce = (obj) => {\n"
"    const key = JSON.stringify(obj);\n"
"    if (key === lastSent) return;\n"
"    lastSent = key;\n"
"    post(obj);\n"
"  };\n"
"  const hideBox = () => { if (box) box.style.display = 'none'; };\n"
"  const clearXray = (suppressed) => {\n"
"    hideBox();\n"
"    sendOnce({ kind: 'clear', suppressed: !!suppressed });\n"
"  };\n"
"  let optionDown = false, hasMouse = false, mouseX = 0, mouseY = 0;\n"
"  const inspectPoint = (x, y) => {\n"
"    if (isEditable(document.activeElement)) { clearXray(true); return; }\n"
"    hideBox();\n"
"    const el = document.elementFromPoint(x, y);\n"
"    if (!(el instanceof Element) || el.id === BOX_ID) { clearXray(false); return; }\n"
"    const r = el.getBoundingClientRect();\n"
"    const b = ensureBox();\n"
"    if (b && r.width > 0 && r.height > 0) {\n"
"      b.style.left = r.left + 'px'; b.style.top = r.top + 'px';\n"
"      b.style.width = r.width + 'px'; b.style.height = r.height + 'px';\n"
"      b.style.display = 'block';\n"
"    }\n"
"    const text = (el.innerText || el.textContent || '').trim().replace(/\\s+/g, ' ').slice(0, 80);\n"
"    sendOnce({ kind: 'hover', selector: selFor(el), chain: chainFor(el), tag: el.tagName.toLowerCase(), text, x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height), suppressed: false });\n"
"  };\n"
"  addEventListener('mousemove', (e) => {\n"
"    mouseX = e.clientX; mouseY = e.clientY; hasMouse = true;\n"
"    if (optionDown || e.altKey) inspectPoint(mouseX, mouseY);\n"
"    else clearXray(false);\n"
"  }, true);\n"
"  addEventListener('mouseleave', () => { hasMouse = false; clearXray(false); }, true);\n"
"  addEventListener('keydown', (e) => {\n"
"    if (e.key === 'Alt') {\n"
"      optionDown = true;\n"
"      if (isEditable(document.activeElement)) clearXray(true);\n"
"      else if (hasMouse) inspectPoint(mouseX, mouseY);\n"
"    }\n"
"  }, true);\n"
"  addEventListener('keyup', (e) => {\n"
"    if (e.key === 'Alt') { optionDown = false; clearXray(false); }\n"
"  }, true);\n"
"  addEventListener('focusin', () => {\n"
"    if (isEditable(document.activeElement)) clearXray(true);\n"
"  }, true);\n"
"  addEventListener('focusout', () => {\n"
"    if (optionDown && hasMouse && !isEditable(document.activeElement)) inspectPoint(mouseX, mouseY);\n"
"  }, true);\n"
"  window.__workshopSetOption = (down) => {\n"
"    optionDown = !!down;\n"
"    if (optionDown) {\n"
"      if (isEditable(document.activeElement)) clearXray(true);\n"
"      else if (hasMouse) inspectPoint(mouseX, mouseY);\n"
"    } else {\n"
"      clearXray(false);\n"
"    }\n"
"  };\n"
"  window.__workshopInspectAt = (x, y) => {\n"
"    mouseX = x; mouseY = y; hasMouse = true;\n"
"    inspectPoint(x, y);\n"
"  };\n"
"  window.__workshopSendInput = (spec) => {\n"
"    if (!spec || typeof spec !== 'object') return;\n"
"    if (spec.kind === 'option') { window.__workshopSetOption(!!spec.down); return; }\n"
"    if (spec.kind === 'click') {\n"
"      const el = spec.selector ? document.querySelector(spec.selector) : document.elementFromPoint(spec.x || 0, spec.y || 0);\n"
"      if (el instanceof HTMLElement) { el.focus(); el.click(); }\n"
"      return;\n"
"    }\n"
"    if (spec.kind === 'focus' && spec.selector) {\n"
"      const el = document.querySelector(spec.selector);\n"
"      if (el instanceof HTMLElement) el.focus();\n"
"      return;\n"
"    }\n"
"    if (spec.kind === 'blur') {\n"
"      if (document.activeElement instanceof HTMLElement) document.activeElement.blur();\n"
"      return;\n"
"    }\n"
"    if (spec.kind === 'type') {\n"
"      const el = spec.selector ? document.querySelector(spec.selector) : document.activeElement;\n"
"      if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) {\n"
"        el.focus();\n"
"        el.value = (el.value || '') + String(spec.text || '');\n"
"        el.dispatchEvent(new Event('input', { bubbles: true }));\n"
"      }\n"
"    }\n"
"  };\n"
"})();\n";

@interface ShellStage : WKWebView <WKNavigationDelegate, WKScriptMessageHandler>
@property uint64_t host;
@property uint32_t slot;
@property WKNavigation *load;
@property bool closed;
@end

static NSMutableDictionary<NSString *, ShellStage *> *g_stages;
static NSMutableArray<NSArray *> *g_stage_events;

static NSString *stage_key(uint64_t host, uint32_t slot) { return [NSString stringWithFormat:@"%llu/%u", host, slot]; }

@implementation ShellStage
- (void)emit:(int)kind text:(NSString *)payload {
    if (self.closed || g_stage_events.count >= MOST_STAGE_EVENTS) return;
    NSData *data = [payload dataUsingEncoding:NSUTF8StringEncoding] ?: NSData.data;
    if (data.length > MOST_STAGE_BYTES) return;
    [g_stage_events addObject:@[@(kind), @(self.host), @(self.slot), data]];
    shell_wake();
}

- (void)forgetEvents {
    [g_stage_events filterUsingPredicate:[NSPredicate predicateWithBlock:^BOOL(NSArray *event, NSDictionary *none) {
        (void)none;
        return ![event[1] isEqual:@(self.host)] || ![event[2] isEqual:@(self.slot)];
    }]];
}

- (void)closeStage {
    if (self.closed) return;
    self.closed = true;
    [self forgetEvents];
    [self stopLoading];
    self.navigationDelegate = nil;
    WKUserContentController *ucc = self.configuration.userContentController;
    [ucc removeAllScriptMessageHandlers];
    [ucc removeAllScriptMessageHandlersFromContentWorld:workshop_world()];
    [ucc removeAllUserScripts];
    shell_slot_put(self.host, self.slot, nil);
    [self removeFromSuperview];
    SEL closeSel = NSSelectorFromString(@"_close");
    if ([self respondsToSelector:closeSel]) ((void (*)(id, SEL))objc_msgSend)(self, closeSel);
}

- (BOOL)acceptsFirstMouse:(NSEvent *)e { (void)e; return YES; }

- (void)userContentController:(WKUserContentController *)c didReceiveScriptMessage:(WKScriptMessage *)m {
    (void)c;
    if (self.closed || !m.frameInfo.isMainFrame || ![m.body isKindOfClass:NSString.class]) return;
    if ([m.name isEqualToString:@"xray"]) [self emit:STAGE_NET text:m.body];
    else if ([m.name isEqualToString:@"ours"]) [self emit:STAGE_XRAY text:m.body];
}

- (void)webView:(WKWebView *)w didFinishNavigation:(WKNavigation *)n {
    (void)w;
    if (self.closed || n != self.load) return;
    [self emit:STAGE_LOADED text:self.URL.absoluteString ?: @""];
}

- (void)webView:(WKWebView *)w didFailNavigation:(WKNavigation *)n withError:(NSError *)error {
    (void)w;
    if (self.closed || n != self.load) return;
    if ([error.domain isEqualToString:NSURLErrorDomain] && error.code == NSURLErrorCancelled) return;
    [self emit:STAGE_FAILED text:error.localizedDescription ?: @"navigation failed"];
}

- (void)webView:(WKWebView *)w didFailProvisionalNavigation:(WKNavigation *)n withError:(NSError *)error {
    [self webView:w didFailNavigation:n withError:error];
}

- (void)webViewWebContentProcessDidTerminate:(WKWebView *)w {
    (void)w;
    if (!self.closed) [self emit:STAGE_CLOSED text:@"the stage's web process stopped"];
}
@end

static void stage_broadcast_option(bool down) {
    NSString *js = down ? @"window.__workshopSetOption && window.__workshopSetOption(true)"
                        : @"window.__workshopSetOption && window.__workshopSetOption(false)";
    for (ShellStage *stage in g_stages.allValues) {
        [stage evaluateJavaScript:js inFrame:nil inContentWorld:workshop_world() completionHandler:nil];
    }
}

static void stage_init_once(void) {
    if (g_stages) return;
    g_stages = [NSMutableDictionary new];
    g_stage_events = [NSMutableArray new];
    [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskFlagsChanged handler:^NSEvent *(NSEvent *e) {
        stage_broadcast_option((e.modifierFlags & NSEventModifierFlagOption) != 0);
        return e;
    }];
    [NSNotificationCenter.defaultCenter addObserverForName:NSWindowWillCloseNotification object:nil queue:nil usingBlock:^(NSNotification *n) {
        uint64_t host = shell_host((NSWindow *)n.object);
        if (!host) return;
        for (NSString *k in g_stages.allKeys.copy) {
            ShellStage *stage = g_stages[k];
            if (stage.host != host) continue;
            [stage closeStage];
            [g_stages removeObjectForKey:k];
        }
    }];
}

static bool is_allowed_stage_url(NSURL *url) {
    NSString *scheme = url.scheme.lowercaseString ?: @"";
    return ([scheme isEqualToString:@"http"] || [scheme isEqualToString:@"https"]) && url.host.length > 0;
}

uint64_t shell_stage_open(uint64_t host, uint32_t slot, const uint8_t *url_bytes, size_t len) {
    stage_init_once();
    NSString *raw = stage_text(url_bytes, len);
    NSURL *url = [NSURL URLWithString:raw];
    if (!url || !is_allowed_stage_url(url)) return 0;

    NSString *k = stage_key(host, slot);
    ShellStage *stage = g_stages[k];
    if (!stage) {
        WKWebViewConfiguration *cfg = [WKWebViewConfiguration new];
        cfg.websiteDataStore = WKWebsiteDataStore.nonPersistentDataStore;
        WKUserContentController *ucc = cfg.userContentController;
        [ucc addUserScript:[[WKUserScript alloc] initWithSource:STAGE_NET_JS
            injectionTime:WKUserScriptInjectionTimeAtDocumentStart forMainFrameOnly:YES inContentWorld:WKContentWorld.pageWorld]];
        [ucc addUserScript:[[WKUserScript alloc] initWithSource:STAGE_XRAY_JS
            injectionTime:WKUserScriptInjectionTimeAtDocumentStart forMainFrameOnly:YES inContentWorld:workshop_world()]];

        stage = [[ShellStage alloc] initWithFrame:NSMakeRect(0, 0, 800, 600) configuration:cfg];
        stage.host = host;
        stage.slot = slot;
        stage.navigationDelegate = stage;
        if (@available(macOS 13.3, *)) stage.inspectable = YES;
        // Keeps rAF & layout alive when driven behind other windows in headless / drive tests (Spike 2).
        SEL occSel = NSSelectorFromString(@"_setWindowOcclusionDetectionEnabled:");
        if ([stage respondsToSelector:occSel]) ((void (*)(id, SEL, BOOL))objc_msgSend)(stage, occSel, NO);

        [ucc addScriptMessageHandler:stage contentWorld:WKContentWorld.pageWorld name:@"xray"];
        [ucc addScriptMessageHandler:stage contentWorld:workshop_world() name:@"ours"];
        g_stages[k] = stage;
        shell_slot_put(host, slot, stage);
    }
    stage.load = [stage loadRequest:[NSURLRequest requestWithURL:url]];
    return (uint64_t)(__bridge void *)stage;
}

void shell_stage_inspect_at(uint64_t host, uint32_t slot, double x, double y) {
    ShellStage *stage = g_stages[stage_key(host, slot)];
    if (!stage) return;
    [stage callAsyncJavaScript:@"if (window.__workshopInspectAt) window.__workshopInspectAt(x, y)"
        arguments:@{ @"x": @(x), @"y": @(y) } inFrame:nil inContentWorld:workshop_world() completionHandler:nil];
}

void shell_stage_send_input(uint64_t host, uint32_t slot, const uint8_t *json, size_t len) {
    ShellStage *stage = g_stages[stage_key(host, slot)];
    if (!stage) return;
    [stage callAsyncJavaScript:@"if (window.__workshopSendInput) window.__workshopSendInput(JSON.parse(json))"
        arguments:@{ @"json": stage_text(json, len) } inFrame:nil inContentWorld:workshop_world() completionHandler:nil];
}

void shell_stage_option(uint64_t host, uint32_t slot, uint64_t down) {
    ShellStage *stage = g_stages[stage_key(host, slot)];
    if (!stage) return;
    NSString *js = down ? @"window.__workshopSetOption && window.__workshopSetOption(true)"
                        : @"window.__workshopSetOption && window.__workshopSetOption(false)";
    [stage evaluateJavaScript:js inFrame:nil inContentWorld:workshop_world() completionHandler:nil];
}

void shell_stage_close(uint64_t host, uint32_t slot) {
    @autoreleasepool {
        NSString *k = stage_key(host, slot);
        ShellStage *stage = g_stages[k];
        if (!stage) return;
        [stage closeStage];
        [g_stages removeObjectForKey:k];
    }
    shell_wake();
}

void shell_stage_close_all(void) {
    @autoreleasepool {
        for (NSString *k in g_stages.allKeys.copy) {
            [g_stages[k] closeStage];
            [g_stages removeObjectForKey:k];
        }
    }
    shell_wake();
}

uint64_t shell_stage_web_pid(uint64_t host, uint32_t slot) {
    ShellStage *stage = g_stages[stage_key(host, slot)];
    if (!stage) return 0;
    SEL sel = NSSelectorFromString(@"_webProcessIdentifier");
    if (![stage respondsToSelector:sel]) return 0;
    pid_t pid = ((pid_t (*)(id, SEL))objc_msgSend)(stage, sel);
    return pid > 0 ? (uint64_t)pid : 0;
}

uint64_t shell_stage_next(uint64_t *head, size_t count) {
    NSArray *event = g_stage_events.firstObject;
    if (!event || count < 4) return 0;
    for (int i = 0; i < 3; i++) head[i] = [event[i] unsignedLongLongValue];
    head[3] = [event[3] length];
    return 1;
}

void shell_stage_take(uint8_t *out, size_t len) {
    if (!g_stage_events.count) return;
    [g_stage_events.firstObject[3] getBytes:out length:len];
    [g_stage_events removeObjectAtIndex:0];
}
