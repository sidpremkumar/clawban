// Live web app stages for Clawban Workshop (S1 + S2): a separate WKWebView subclass (`ShellStage`) mounted through
// `shell_slot_put` (slots.m), completely air-gapped from `ShellPage` (page.m) and `pick.m`.
// Each stage owns an independent WKWebsiteDataStore.nonPersistentDataStore (100% cookie/localStorage isolation per persona),
// injects a DocumentStart network + browser chaos shim in `pageWorld` (fetch, XHR, WebSocket, EventSource, PerformanceResourceTiming
// Uncovered markers, deterministic event-order HoldUntil/Delay/Drop/Duplicate with D5 Foreign refusal, virtual Date/TZ/network),
// and an isolated `workshop` WKContentWorld for Shift / Inspect X-Ray (suppressed while an editable element has focus).
#import "shell.h"
#import <WebKit/WebKit.h>
#import <objc/message.h>

enum { STAGE_LOADED = 1, STAGE_FAILED, STAGE_NET, STAGE_XRAY, STAGE_CLOSED, STAGE_PIN, STAGE_SEMANTIC, STAGE_ESCAPE };
enum { MOST_STAGE_EVENTS = 2000, MOST_STAGE_BYTES = 1 << 20 };
extern NSString *const STAGE_PICK_JS;

static WKContentWorld *workshop_world(void) { return [WKContentWorld worldWithName:@"workshop"]; }

static NSString *stage_text(const uint8_t *bytes, size_t len) {
    return [[NSString alloc] initWithBytes:bytes length:len encoding:NSUTF8StringEncoding] ?: @"";
}

// Validates JSON object text and returns canonical serialized JSON (or nil if invalid), preventing script injection.
static NSString *canonical_json_object(NSString *raw) {
    if (!raw.length) return nil;
    NSData *data = [raw dataUsingEncoding:NSUTF8StringEncoding];
    if (!data) return nil;
    id obj = [NSJSONSerialization JSONObjectWithData:data options:0 error:nil];
    if (![obj isKindOfClass:NSDictionary.class]) return nil;
    NSData *clean = [NSJSONSerialization dataWithJSONObject:obj options:0 error:nil];
    return clean ? [[NSString alloc] initWithData:clean encoding:NSUTF8StringEncoding] : nil;
}

// Runs in `pageWorld` at DocumentStart (main frame only):
// 1. Intercepts fetch, XMLHttpRequest, WebSocket, and EventSource against the installed deterministic event-order schedule.
// 2. Enforces D5 Foreign write Duplicate hard refusal (0 duplicates sent).
// 3. Emits FlowUnit deltas + PerformanceResourceTiming `Uncovered` markers (e.g. /api/pixel.gif).
// 4. Applies browser chaos handles (virtual Date clock offset, timezone override, offline/3G throttle, role).
// 5. Preserves S1 DOM mutation attribution for Shift / Inspect X-Ray.
static NSString *const STAGE_NET_JS = @""
"(() => {\n"
"  if (window.__workshopNetInstalled) return;\n"
"  window.__workshopNetInstalled = true;\n"
"  const XRAY_BOX_ID = '__workshop_xray_box';\n"
"  const selFor = (el) => {\n"
"    if (!(el instanceof Element)) return '';\n"
"    if (el.id === XRAY_BOX_ID || el.id === '__workshop_xray_badge') return '';\n"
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
"      if (el.id === XRAY_BOX_ID || el.id === '__workshop_xray_badge') return;\n"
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
"  const recordNet = (id, transport, method, url, status, durationMs, clickSelector, error, traceparent) => {\n"
"    const m = String(method || 'GET').toUpperCase();\n"
"    const u = String(url || '');\n"
"    post({ kind: 'net', id, transport, method: m, url: u, status: status || 0, durationMs: +Number(durationMs || 0).toFixed(2), clickSelector: clickSelector || '', error: error || '', traceparent: traceparent || '' });\n"
"    recent.push({ id, ts: performance.now(), sent: new Set() });\n"
"    if (recent.length > 16) recent.shift();\n"
"  };\n"
"  const emitFlow = (id, transport, method, url, status, startMs, durationMs, coverage, state, detail) => {\n"
"    post({ kind: 'flow', id, transport, method: String(method || 'GET').toUpperCase(), url: String(url || ''), status: status || 0, startMs: +Number(startMs || 0).toFixed(2), durationMs: +Number(durationMs || 0).toFixed(2), coverage, state, detail: detail || '' });\n"
"  };\n"
"  // --- Browser Chaos Handles (Clock, Timezone, Network, Role) ---\n"
"  let chaos = Object.assign({ clockOffsetMs: 0, timezone: '', network: 'normal', role: '' }, window.__workshopBootChaos || {});\n"
"  const OrigDate = window.Date;\n"
"  function WorkshopDate(...args) {\n"
"    if (!(this instanceof WorkshopDate)) return new WorkshopDate().toString();\n"
"    if (args.length === 0) return new OrigDate(OrigDate.now() + (Number(chaos.clockOffsetMs) || 0));\n"
"    return new OrigDate(...args);\n"
"  }\n"
"  WorkshopDate.prototype = OrigDate.prototype;\n"
"  Object.setPrototypeOf(WorkshopDate, OrigDate);\n"
"  WorkshopDate.now = () => OrigDate.now() + (Number(chaos.clockOffsetMs) || 0);\n"
"  WorkshopDate.UTC = OrigDate.UTC;\n"
"  WorkshopDate.parse = OrigDate.parse;\n"
"  window.Date = WorkshopDate;\n"
"  const OrigDTF = Intl.DateTimeFormat;\n"
"  const PatchedDTF = function(locales, options) {\n"
"    const opts = options ? Object.assign({}, options) : {};\n"
"    if (chaos.timezone && !opts.timeZone) opts.timeZone = chaos.timezone;\n"
"    return new OrigDTF(locales, opts);\n"
"  };\n"
"  PatchedDTF.prototype = OrigDTF.prototype;\n"
"  PatchedDTF.supportedLocalesOf = OrigDTF.supportedLocalesOf;\n"
"  try { Intl.DateTimeFormat = PatchedDTF; } catch (_) {}\n"
"  const origTzOffset = OrigDate.prototype.getTimezoneOffset;\n"
"  OrigDate.prototype.getTimezoneOffset = function() {\n"
"    if (!chaos.timezone) return origTzOffset.call(this);\n"
"    try {\n"
"      const parts = new OrigDTF('en-US', { timeZone: chaos.timezone, timeZoneName: 'shortOffset' }).formatToParts(this);\n"
"      const tz = (parts.find((p) => p.type === 'timeZoneName') || {}).value || 'GMT';\n"
"      if (tz === 'GMT' || tz === 'UTC') return 0;\n"
"      const m = tz.match(/GMT([+-])(\\d+)(?::(\\d+))?/);\n"
"      if (m) {\n"
"        const sign = m[1] === '+' ? -1 : 1;\n"
"        return sign * (parseInt(m[2], 10) * 60 + parseInt(m[3] || '0', 10));\n"
"      }\n"
"    } catch (_) {}\n"
"    return origTzOffset.call(this);\n"
"  };\n"
"  try {\n"
"    Object.defineProperty(Navigator.prototype, 'onLine', { configurable: true, get() { return chaos.network !== 'offline'; } });\n"
"  } catch (_) {}\n"
"  window.__workshopRole = chaos.role || '';\n"
"  window.__workshopApplyChaos = (next) => {\n"
"    const wasOffline = chaos.network === 'offline';\n"
"    chaos = Object.assign({ clockOffsetMs: 0, timezone: '', network: 'normal', role: '' }, next || {});\n"
"    window.__workshopRole = chaos.role || '';\n"
"    const isOffline = chaos.network === 'offline';\n"
"    if (!wasOffline && isOffline) window.dispatchEvent(new Event('offline'));\n"
"    if (wasOffline && !isOffline) window.dispatchEvent(new Event('online'));\n"
"    try { window.dispatchEvent(new CustomEvent('workshop:chaos', { detail: Object.assign({}, chaos) })); } catch (_) {}\n"
"  };\n"
"  // --- Deterministic Event-Order Schedule Engine & Bounded Pending Queue ---\n"
"  const defaultCaps = { maxBytes: 4194304, maxMessages: 128, maxDurationMs: 15000 };\n"
"  let schedule = Object.assign({ tier: 'Foreign', caps: defaultCaps, rules: [] }, window.__workshopBootSchedule || {});\n"
"  const pending = [];\n"
"  let pendingBytes = 0, activeTimers = 0, refusedCount = 0, duplicateSentCount = 0, uncoveredCount = 0;\n"
"  let ruleHits = Object.create(null);\n"
"  const isWrite = (m) => /^(POST|PUT|PATCH|DELETE|WS)$/i.test(String(m || ''));\n"
"  const matchOp = (op, transport, method, url) => {\n"
"    if (!op) return false;\n"
"    if (op.transport && op.transport.toLowerCase() !== String(transport || '').toLowerCase()) return false;\n"
"    if (op.method && op.method.toUpperCase() !== String(method || '').toUpperCase()) return false;\n"
"    if (op.pathContains && String(url || '').indexOf(op.pathContains) === -1) return false;\n"
"    return true;\n"
"  };\n"
"  const flushPending = () => {\n"
"    while (pending.length) {\n"
"      const item = pending.shift();\n"
"      if (item.timerId) { clearTimeout(item.timerId); activeTimers = Math.max(0, activeTimers - 1); }\n"
"      pendingBytes = Math.max(0, pendingBytes - item.bytes);\n"
"      try { item.run(); } catch (_) {}\n"
"    }\n"
"  };\n"
"  window.__workshopApplySchedule = (next) => {\n"
"    flushPending();\n"
"    ruleHits = Object.create(null);\n"
"    const caps = Object.assign({}, defaultCaps, (next && next.caps) || {});\n"
"    schedule = { tier: (next && next.tier) || 'Foreign', caps, rules: (next && Array.isArray(next.rules)) ? next.rules : [] };\n"
"  };\n"
"  const evalRule = (transport, method, url) => {\n"
"    const m = String(method || 'GET').toUpperCase();\n"
"    for (const r of (schedule.rules || [])) {\n"
"      if (!r || r.enabled === false || !matchOp(r.matchOp, transport, m, url)) continue;\n"
"      const key = String(r.id || 0);\n"
"      ruleHits[key] = (ruleHits[key] || 0) + 1;\n"
"      const occ = Number((r.matchOp && r.matchOp.occurrence) || 0);\n"
"      if (occ > 0 && ruleHits[key] !== occ) continue;\n"
"      if (r.action === 'duplicate' && schedule.tier === 'Foreign' && isWrite(m)) {\n"
"        refusedCount++;\n"
"        const reason = 'Clawban didn\\'t start this site, so it won\\'t send ' + m + ' twice. Look, delay and drop work.';\n"
"        post({ kind: 'refused', ruleId: r.id || 0, tier: 'Foreign', method: m, url: String(url || ''), reason });\n"
"        return { action: 'refused', rule: r, reason };\n"
"      }\n"
"      return { action: r.action || 'pass', rule: r };\n"
"    }\n"
"    return { action: 'pass', rule: null };\n"
"  };\n"
"  const enqueueHold = (id, rule, transport, method, url, bytes, startMs, runFn) => {\n"
"    const caps = schedule.caps || defaultCaps;\n"
"    if (!rule || !rule.releaseAfter || pending.length >= caps.maxMessages || pendingBytes + bytes > caps.maxBytes) {\n"
"      runFn();\n"
"      return;\n"
"    }\n"
"    const rel = rule.releaseAfter;\n"
"    const relDesc = (rel.method || '*') + ' ' + (rel.pathContains || '*');\n"
"    emitFlow(id, transport, method, url, 0, startMs, 0, 'covered', 'held', 'Held until ' + relDesc);\n"
"    const entry = { id, transport, method, url, bytes, releaseAfter: rel, releaseSeen: 0, timerId: 0, run: runFn };\n"
"    activeTimers++;\n"
"    entry.timerId = setTimeout(() => {\n"
"      const idx = pending.indexOf(entry);\n"
"      if (idx !== -1) pending.splice(idx, 1);\n"
"      activeTimers = Math.max(0, activeTimers - 1);\n"
"      pendingBytes = Math.max(0, pendingBytes - entry.bytes);\n"
"      entry.timerId = 0;\n"
"      runFn();\n"
"    }, Math.max(100, Number(caps.maxDurationMs) || 15000));\n"
"    pendingBytes += bytes;\n"
"    pending.push(entry);\n"
"  };\n"
"  const releasePending = (transport, method, url) => {\n"
"    if (!pending.length) return;\n"
"    const toRun = [];\n"
"    for (let i = 0; i < pending.length; ) {\n"
"      const item = pending[i];\n"
"      if (matchOp(item.releaseAfter, transport, method, url)) {\n"
"        item.releaseSeen++;\n"
"        const want = Math.max(1, Number(item.releaseAfter.occurrence) || 1);\n"
"        if (item.releaseSeen >= want) {\n"
"          pending.splice(i, 1);\n"
"          if (item.timerId) { clearTimeout(item.timerId); activeTimers = Math.max(0, activeTimers - 1); item.timerId = 0; }\n"
"          pendingBytes = Math.max(0, pendingBytes - item.bytes);\n"
"          toRun.push(item.run);\n"
"          continue;\n"
"        }\n"
"      }\n"
"      i++;\n"
"    }\n"
"    if (toRun.length) Promise.resolve().then(() => { for (const fn of toRun) { try { fn(); } catch (_) {} } });\n"
"  };\n"
"  const delayRun = (ms, fn) => {\n"
"    activeTimers++;\n"
"    setTimeout(() => { activeTimers = Math.max(0, activeTimers - 1); fn(); }, ms);\n"
"  };\n"
"  window.__workshopStats = () => ({ pending: pending.length, pendingBytes, activeTimers, refusedCount, duplicateSentCount, uncoveredCount });\n"
"  // --- 1. fetch interception ---\n"
"  const isProxyCovered = (u) => {\n"
"    if (!window.__workshopOwnedOrigin) return false;\n"
"    try { return new URL(String(u || ''), location.href).origin === window.__workshopOwnedOrigin; } catch (_) { return false; }\n"
"  };\n"
"  const origFetch = window.fetch.bind(window);\n"
"  window.fetch = function(input, init) {\n"
"    const id = nextId++;\n"
"    const t0 = performance.now();\n"
"    const url = typeof input === 'string' ? input : (input && input.url) || '';\n"
"    const method = String((init && init.method) || (input && input.method) || 'GET').toUpperCase();\n"
"    const clickSel = (t0 - lastClick.ts < 800) ? lastClick.selector : '';\n"
"    const bodyBytes = init && typeof init.body === 'string' ? init.body.length : 0;\n"
"    const proxied = isProxyCovered(url);\n"
"    if (chaos.network === 'offline') {\n"
"      emitFlow(id, 'fetch', method, url, 0, t0, 0, 'covered', 'dropped', 'Offline');\n"
"      recordNet(id, 'fetch', method, url, 0, 0, clickSel, 'Offline');\n"
"      return Promise.reject(new TypeError('Failed to fetch (Workshop Offline)'));\n"
"    }\n"
"    const decision = proxied ? { action: 'pass', rule: null } : evalRule('fetch', method, url);\n"
"    if (decision.action === 'drop') {\n"
"      emitFlow(id, 'fetch', method, url, 0, t0, 0, 'covered', 'dropped', 'Dropped by schedule');\n"
"      recordNet(id, 'fetch', method, url, 0, 0, clickSel, 'Dropped by schedule');\n"
"      return Promise.reject(new TypeError('Dropped by Workshop schedule'));\n"
"    }\n"
"    const execOnce = (extraDetail) => origFetch(input, init).then((res) => {\n"
"      const dur = performance.now() - t0;\n"
"      const st = decision.action === 'refused' ? 'refused' : 'done';\n"
"      const det = extraDetail || (decision.action === 'refused' ? 'Not allowed on a site that Clawban didn\\'t start' : '');\n"
"      if (!proxied) emitFlow(id, 'fetch', method, url, res.status, t0, dur, 'covered', st, det);\n"
"      const tp = (res.headers && res.headers.get && res.headers.get('traceparent')) || '';\n"
"      recordNet(id, 'fetch', method, url, res.status, dur, clickSel, '', tp);\n"
"      if (decision.action === 'duplicate' && decision.rule) {\n"
"        const copies = Math.min(Number(decision.rule.duplicateCount) || 1, 5);\n"
"        for (let c = 0; c < copies; c++) { duplicateSentCount++; origFetch(input, init).catch(() => {}); }\n"
"      }\n"
"      if (!proxied) releasePending('fetch', method, url);\n"
"      return res;\n"
"    }, (err) => {\n"
"      const dur = performance.now() - t0;\n"
"      if (!proxied) emitFlow(id, 'fetch', method, url, 0, t0, dur, 'covered', 'dropped', String(err));\n"
"      recordNet(id, 'fetch', method, url, 0, dur, clickSel, String(err));\n"
"      if (!proxied) releasePending('fetch', method, url);\n"
"      throw err;\n"
"    });\n"
"    const netDelay = chaos.network === '3g' ? 400 : 0;\n"
"    if (decision.action === 'holdUntil') {\n"
"      return new Promise((resolve, reject) => {\n"
"        enqueueHold(id, decision.rule, 'fetch', method, url, bodyBytes, t0, () => {\n"
"          const go = () => execOnce('Released after hold').then(resolve, reject);\n"
"          if (netDelay > 0) delayRun(netDelay, go); else go();\n"
"        });\n"
"      });\n"
"    }\n"
"    const totalDelay = (decision.action === 'delay' ? Math.min(Number(decision.rule.delayMs) || 0, (schedule.caps || defaultCaps).maxDurationMs) : 0) + netDelay;\n"
"    if (totalDelay > 0) {\n"
"      emitFlow(id, 'fetch', method, url, 0, t0, 0, 'covered', 'delayed', netDelay ? 'Slow 3G (' + totalDelay + 'ms)' : 'Delayed ' + totalDelay + 'ms');\n"
"      return new Promise((resolve, reject) => delayRun(totalDelay, () => execOnce('Delayed ' + totalDelay + 'ms').then(resolve, reject)));\n"
"    }\n"
"    return execOnce('');\n"
"  };\n"
"  // --- 2. XMLHttpRequest interception ---\n"
"  const origOpen = XMLHttpRequest.prototype.open;\n"
"  const origSend = XMLHttpRequest.prototype.send;\n"
"  const origSetHeader = XMLHttpRequest.prototype.setRequestHeader;\n"
"  XMLHttpRequest.prototype.open = function(method, url) {\n"
"    this.__workshopXhr = { method: String(method || 'GET').toUpperCase(), url: String(url || ''), headers: [] };\n"
"    return origOpen.apply(this, arguments);\n"
"  };\n"
"  XMLHttpRequest.prototype.setRequestHeader = function(k, v) {\n"
"    if (this.__workshopXhr) this.__workshopXhr.headers.push([k, v]);\n"
"    return origSetHeader.apply(this, arguments);\n"
"  };\n"
"  XMLHttpRequest.prototype.send = function(body) {\n"
"    const xhr = this;\n"
"    const id = nextId++;\n"
"    const meta = xhr.__workshopXhr || { method: 'GET', url: '', headers: [] };\n"
"    const t0 = performance.now();\n"
"    const clickSel = (t0 - lastClick.ts < 800) ? lastClick.selector : '';\n"
"    const bodyBytes = typeof body === 'string' ? body.length : 0;\n"
"    const proxied = isProxyCovered(meta.url);\n"
"    const failXhr = (msg) => {\n"
"      if (!proxied) emitFlow(id, 'xhr', meta.method, meta.url, 0, t0, 0, 'covered', 'dropped', msg);\n"
"      recordNet(id, 'xhr', meta.method, meta.url, 0, 0, clickSel, msg);\n"
"      delayRun(0, () => { xhr.dispatchEvent(new ProgressEvent('error')); xhr.dispatchEvent(new ProgressEvent('loadend')); });\n"
"    };\n"
"    if (chaos.network === 'offline') { failXhr('Offline'); return; }\n"
"    const decision = proxied ? { action: 'pass', rule: null } : evalRule('xhr', meta.method, meta.url);\n"
"    if (decision.action === 'drop') { failXhr('Dropped by schedule'); return; }\n"
"    const fire = (extraDetail) => {\n"
"      xhr.addEventListener('loadend', () => {\n"
"        const dur = performance.now() - t0;\n"
"        const st = decision.action === 'refused' ? 'refused' : (xhr.status === 0 ? 'dropped' : 'done');\n"
"        const det = extraDetail || (decision.action === 'refused' ? 'Not allowed on a site that Clawban didn\\'t start' : '');\n"
"        if (!proxied) emitFlow(id, 'xhr', meta.method, meta.url, xhr.status, t0, dur, 'covered', st, det);\n"
"        const tp = (xhr.getResponseHeader && xhr.getResponseHeader('traceparent')) || '';\n"
"        recordNet(id, 'xhr', meta.method, meta.url, xhr.status, dur, clickSel, xhr.status === 0 ? 'network error' : '', tp);\n"
"        if (decision.action === 'duplicate' && decision.rule) {\n"
"          const copies = Math.min(Number(decision.rule.duplicateCount) || 1, 5);\n"
"          for (let c = 0; c < copies; c++) {\n"
"            duplicateSentCount++;\n"
"            const dup = new XMLHttpRequest();\n"
"            origOpen.call(dup, meta.method, meta.url, true);\n"
"            for (const [hk, hv] of meta.headers) origSetHeader.call(dup, hk, hv);\n"
"            origSend.call(dup, body);\n"
"          }\n"
"        }\n"
"        if (!proxied) releasePending('xhr', meta.method, meta.url);\n"
"      }, { once: true });\n"
"      origSend.call(xhr, body);\n"
"    };\n"
"    const netDelay = chaos.network === '3g' ? 400 : 0;\n"
"    if (decision.action === 'holdUntil') {\n"
"      enqueueHold(id, decision.rule, 'xhr', meta.method, meta.url, bodyBytes, t0, () => {\n"
"        if (netDelay > 0) delayRun(netDelay, () => fire('Released after hold')); else fire('Released after hold');\n"
"      });\n"
"      return;\n"
"    }\n"
"    const totalDelay = (decision.action === 'delay' ? Math.min(Number(decision.rule.delayMs) || 0, (schedule.caps || defaultCaps).maxDurationMs) : 0) + netDelay;\n"
"    if (totalDelay > 0) {\n"
"      emitFlow(id, 'xhr', meta.method, meta.url, 0, t0, 0, 'covered', 'delayed', 'Delayed ' + totalDelay + 'ms');\n"
"      delayRun(totalDelay, () => fire('Delayed ' + totalDelay + 'ms'));\n"
"      return;\n"
"    }\n"
"    fire('');\n"
"  };\n"
"  // --- 3. WebSocket interception ---\n"
"  const OrigWS = window.WebSocket;\n"
"  if (typeof OrigWS === 'function') {\n"
"    const PatchedWS = function(url, protocols) {\n"
"      const wsUrl = String(url || '');\n"
"      const ws = protocols !== undefined ? new OrigWS(url, protocols) : new OrigWS(url);\n"
"      const origWsSend = ws.send.bind(ws);\n"
"      ws.send = function(data) {\n"
"        const id = nextId++; const t0 = performance.now();\n"
"        const bytes = typeof data === 'string' ? data.length : (data && data.byteLength) || 0;\n"
"        if (chaos.network === 'offline') { emitFlow(id, 'ws', 'WS', wsUrl, 0, t0, 0, 'covered', 'dropped', 'Offline'); return; }\n"
"        const decision = evalRule('ws', 'WS', wsUrl);\n"
"        if (decision.action === 'drop') { emitFlow(id, 'ws', 'WS', wsUrl, 0, t0, 0, 'covered', 'dropped', 'Dropped by schedule'); return; }\n"
"        const doSend = (det) => {\n"
"          origWsSend(data);\n"
"          if (decision.action === 'duplicate' && decision.rule) {\n"
"            const copies = Math.min(Number(decision.rule.duplicateCount) || 1, 5);\n"
"            for (let c = 0; c < copies; c++) { duplicateSentCount++; origWsSend(data); }\n"
"          }\n"
"          emitFlow(id, 'ws', 'WS', wsUrl, 101, t0, performance.now() - t0, 'covered', decision.action === 'refused' ? 'refused' : 'done', det || 'ws send');\n"
"          releasePending('ws', 'WS', wsUrl);\n"
"        };\n"
"        if (decision.action === 'holdUntil') { enqueueHold(id, decision.rule, 'ws', 'WS', wsUrl, bytes, t0, () => doSend('Released after hold')); return; }\n"
"        const ms = (decision.action === 'delay' ? Number(decision.rule.delayMs) || 0 : 0) + (chaos.network === '3g' ? 400 : 0);\n"
"        if (ms > 0) { emitFlow(id, 'ws', 'WS', wsUrl, 0, t0, 0, 'covered', 'delayed', 'Delayed ' + ms + 'ms'); delayRun(ms, () => doSend('Delayed ' + ms + 'ms')); return; }\n"
"        doSend('');\n"
"      };\n"
"      ws.addEventListener('message', () => {\n"
"        const id = nextId++;\n"
"        emitFlow(id, 'ws', 'WS', wsUrl, 101, performance.now(), 0, 'covered', 'done', 'ws recv');\n"
"        releasePending('ws', 'WS', wsUrl);\n"
"      });\n"
"      return ws;\n"
"    };\n"
"    PatchedWS.prototype = OrigWS.prototype;\n"
"    PatchedWS.CONNECTING = OrigWS.CONNECTING; PatchedWS.OPEN = OrigWS.OPEN;\n"
"    PatchedWS.CLOSING = OrigWS.CLOSING; PatchedWS.CLOSED = OrigWS.CLOSED;\n"
"    window.WebSocket = PatchedWS;\n"
"  }\n"
"  // --- 4. EventSource (SSE) interception ---\n"
"  const OrigES = window.EventSource;\n"
"  if (typeof OrigES === 'function') {\n"
"    const PatchedES = function(url, cfg) {\n"
"      const sseUrl = String(url || '');\n"
"      const es = new OrigES(url, cfg);\n"
"      if (chaos.network === 'offline') {\n"
"        emitFlow(nextId++, 'sse', 'SSE', sseUrl, 0, performance.now(), 0, 'covered', 'dropped', 'Offline');\n"
"        delayRun(0, () => { es.close(); es.dispatchEvent(new Event('error')); });\n"
"        return es;\n"
"      }\n"
"      es.addEventListener('message', () => {\n"
"        const id = nextId++;\n"
"        const decision = evalRule('sse', 'SSE', sseUrl);\n"
"        if (decision.action === 'drop') { emitFlow(id, 'sse', 'SSE', sseUrl, 0, performance.now(), 0, 'covered', 'dropped', 'Dropped SSE'); return; }\n"
"        emitFlow(id, 'sse', 'SSE', sseUrl, 200, performance.now(), 0, 'covered', 'done', 'sse message');\n"
"        releasePending('sse', 'SSE', sseUrl);\n"
"      });\n"
"      return es;\n"
"    };\n"
"    PatchedES.prototype = OrigES.prototype;\n"
"    PatchedES.CONNECTING = OrigES.CONNECTING; PatchedES.OPEN = OrigES.OPEN; PatchedES.CLOSED = OrigES.CLOSED;\n"
"    window.EventSource = PatchedES;\n"
"  }\n"
"  // --- 5. PerformanceResourceTiming -> Uncovered markers (e.g. /api/pixel.gif) ---\n"
"  const seenUncovered = new Set();\n"
"  const reportUncovered = (entry) => {\n"
"    if (!entry || !entry.name) return;\n"
"    if (isProxyCovered(entry.name)) return;\n"
"    const init = String(entry.initiatorType || 'resource').toLowerCase();\n"
"    if (init === 'fetch' || init === 'xmlhttprequest') return;\n"
"    const key = entry.name + '@' + Math.round(entry.startTime || 0);\n"
"    if (seenUncovered.has(key)) return;\n"
"    seenUncovered.add(key);\n"
"    uncoveredCount++;\n"
"    emitFlow(nextId++, init, 'GET', entry.name, entry.responseStatus || 200, entry.startTime || 0, entry.duration || 0, 'uncovered', 'done', 'Uncovered (' + init + ')');\n"
"  };\n"
"  try {\n"
"    new PerformanceObserver((list) => { for (const e of list.getEntries()) reportUncovered(e); }).observe({ type: 'resource', buffered: true });\n"
"  } catch (_) {}\n"
"  window.addEventListener('load', () => {\n"
"    try { for (const e of performance.getEntriesByType('resource')) reportUncovered(e); } catch (_) {}\n"
"  }, { once: true });\n"
"})();\n";

// Runs in the isolated `workshop` WKContentWorld so page scripts cannot tamper with it.
// Suppresses Shift X-Ray whenever an editable DOM element has focus (input, textarea, select, [contenteditable]).
// Supports both bare Shift hold (never collides with Option/Voice/Hex or ⌘ shortcuts) and toggleable Inspect mode (⇧⌘X).
static NSString *const STAGE_XRAY_JS = @""
"(() => {\n"
"  if (window.__workshopWorldInstalled) return;\n"
"  window.__workshopWorldInstalled = true;\n"
"  const BOX_ID = '__workshop_xray_box', BADGE_ID = '__workshop_xray_badge';\n"
"  const post = (obj) => {\n"
"    try { window.webkit.messageHandlers.ours.postMessage(JSON.stringify(obj)); } catch (_) {}\n"
"  };\n"
"  const isOwn = (el) => !(el instanceof Element) || el.id === BOX_ID || el.id === BADGE_ID || String(el.id || '').startsWith('__workshop_');\n"
"  const isEditable = (el) => {\n"
"    if (!(el instanceof Element)) return false;\n"
"    const tag = el.tagName;\n"
"    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return true;\n"
"    if (el.isContentEditable) return true;\n"
"    return Boolean(el.closest && el.closest('[contenteditable]:not([contenteditable=\"false\"])'));\n"
"  };\n"
"  const selFor = (el) => {\n"
"    if (isOwn(el)) return '';\n"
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
"  let box = null, badge = null;\n"
"  const ensureBox = () => {\n"
"    if (box && box.isConnected) return box;\n"
"    if (!document.documentElement) return null;\n"
"    box = document.createElement('div');\n"
"    box.id = BOX_ID;\n"
"    box.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483647;border:2px solid #5c85ff;background:rgba(92,133,255,0.14);border-radius:4px;display:none;box-sizing:border-box;';\n"
"    document.documentElement.appendChild(box);\n"
"    return box;\n"
"  };\n"
"  const ensureBadge = () => {\n"
"    if (badge && badge.isConnected) return badge;\n"
"    if (!document.documentElement) return null;\n"
"    badge = document.createElement('div');\n"
"    badge.id = BADGE_ID;\n"
"    badge.textContent = 'INSPECT TRACE · ⇧⌘X · Hover to trace, click to pin';\n"
"    badge.style.cssText = 'position:fixed;top:8px;right:10px;pointer-events:none;z-index:2147483646;padding:4px 10px;border-radius:999px;background:#0e4f68;color:#ecfeff;font:600 11px/1.2 -apple-system,sans-serif;border:1px solid #22d3ee;display:none;';\n"
"    document.documentElement.appendChild(badge);\n"
"    return badge;\n"
"  };\n"
"  let lastSent = '';\n"
"  const sendOnce = (obj) => {\n"
"    const key = JSON.stringify(obj);\n"
"    if (key === lastSent) return;\n"
"    lastSent = key;\n"
"    post(obj);\n"
"  };\n"
"  const hideBox = () => { if (box) box.style.display = 'none'; };\n"
"  const renderBadge = (on) => { const b = on ? ensureBadge() : badge; if (b) b.style.display = on ? 'block' : 'none'; };\n"
"  const clearXray = (suppressed) => {\n"
"    hideBox();\n"
"    sendOnce({ kind: 'clear', suppressed: !!suppressed });\n"
"  };\n"
"  let shiftDown = false, inspectMode = false, hasMouse = false, mouseX = 0, mouseY = 0;\n"
"  const inspectPoint = (x, y, lock) => {\n"
"    if (!inspectMode && isEditable(document.activeElement)) { clearXray(true); return; }\n"
"    hideBox();\n"
"    const el = document.elementFromPoint(x, y);\n"
"    if (isOwn(el)) { if (!inspectMode) clearXray(false); return; }\n"
"    const r = el.getBoundingClientRect();\n"
"    const b = ensureBox();\n"
"    if (b && r.width > 0 && r.height > 0) {\n"
"      b.style.left = r.left + 'px'; b.style.top = r.top + 'px';\n"
"      b.style.width = r.width + 'px'; b.style.height = r.height + 'px';\n"
"      b.style.display = 'block';\n"
"    }\n"
"    const text = (el.innerText || el.textContent || '').trim().replace(/\\s+/g, ' ').slice(0, 80);\n"
"    const payload = { kind: lock ? 'lock' : 'hover', selector: selFor(el), chain: chainFor(el), tag: el.tagName.toLowerCase(), text, x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height), suppressed: false };\n"
"    if (lock) { lastSent = ''; post(payload); }\n"
"    else sendOnce(payload);\n"
"  };\n"
"  const setInspect = (on, notify) => {\n"
"    inspectMode = !!on;\n"
"    renderBadge(inspectMode);\n"
"    if (inspectMode) {\n"
"      if (hasMouse) inspectPoint(mouseX, mouseY, false);\n"
"    } else {\n"
"      if (!shiftDown) clearXray(false);\n"
"    }\n"
"    if (notify) post({ kind: 'inspectMode', on: inspectMode });\n"
"  };\n"
"  addEventListener('mousemove', (e) => {\n"
"    mouseX = e.clientX; mouseY = e.clientY; hasMouse = true;\n"
"    const bareShift = e.shiftKey && !e.metaKey && !e.ctrlKey && !e.altKey;\n"
"    if (inspectMode || shiftDown || bareShift) inspectPoint(mouseX, mouseY, false);\n"
"    else clearXray(false);\n"
"  }, true);\n"
"  addEventListener('mouseleave', () => {\n"
"    hasMouse = false;\n"
"    if (inspectMode) hideBox();\n"
"    else clearXray(false);\n"
"  }, true);\n"
"  addEventListener('keydown', (e) => {\n"
"    if (e.metaKey && e.shiftKey && !e.ctrlKey && !e.altKey && String(e.key || '').toLowerCase() === 'x') {\n"
"      e.preventDefault(); e.stopPropagation();\n"
"      setInspect(!inspectMode, true);\n"
"      return;\n"
"    }\n"
"    if (inspectMode && (e.key === 'Escape' || e.code === 'Escape')) {\n"
"      e.preventDefault(); e.stopPropagation();\n"
"      setInspect(false, true);\n"
"      return;\n"
"    }\n"
"    if (e.key === 'Shift' && !e.metaKey && !e.ctrlKey && !e.altKey) {\n"
"      shiftDown = true;\n"
"      if (!inspectMode && isEditable(document.activeElement)) clearXray(true);\n"
"      else if (hasMouse) inspectPoint(mouseX, mouseY, false);\n"
"    } else if (shiftDown && (e.metaKey || e.ctrlKey || e.altKey)) {\n"
"      shiftDown = false;\n"
"      if (!inspectMode) clearXray(false);\n"
"    }\n"
"  }, true);\n"
"  addEventListener('keyup', (e) => {\n"
"    if (e.key === 'Shift') {\n"
"      shiftDown = false;\n"
"      if (!inspectMode) clearXray(false);\n"
"    }\n"
"  }, true);\n"
"  addEventListener('focusin', () => {\n"
"    if (!inspectMode && isEditable(document.activeElement)) clearXray(true);\n"
"  }, true);\n"
"  addEventListener('focusout', () => {\n"
"    if ((inspectMode || shiftDown) && hasMouse && (inspectMode || !isEditable(document.activeElement))) inspectPoint(mouseX, mouseY, false);\n"
"  }, true);\n"
"  const swallowInspect = (e) => {\n"
"    if (!inspectMode) return;\n"
"    const el = e.target instanceof Element ? e.target : null;\n"
"    if (isOwn(el)) return;\n"
"    e.preventDefault(); e.stopPropagation(); e.stopImmediatePropagation();\n"
"    if (e.type === 'click') {\n"
"      inspectPoint(e.clientX, e.clientY, true);\n"
"      inspectMode = false;\n"
"      renderBadge(false);\n"
"      hideBox();\n"
"      post({ kind: 'inspectMode', on: false });\n"
"    }\n"
"  };\n"
"  for (const ev of ['mousedown', 'mouseup', 'click', 'auxclick']) addEventListener(ev, swallowInspect, true);\n"
"  window.__workshopSetInspectMode = (on) => setInspect(on, false);\n"
"  window.__workshopSetOption = (down) => {\n"
"    shiftDown = !!down;\n"
"    if (shiftDown) {\n"
"      if (!inspectMode && isEditable(document.activeElement)) clearXray(true);\n"
"      else if (hasMouse) inspectPoint(mouseX, mouseY, false);\n"
"    } else if (!inspectMode) {\n"
"      clearXray(false);\n"
"    }\n"
"  };\n"
"  window.__workshopInspectAt = (x, y) => {\n"
"    mouseX = x; mouseY = y; hasMouse = true;\n"
"    inspectPoint(x, y, false);\n"
"  };\n"
"  let replaying = false;\n"
"  const normTxt = (s) => String(s || '').trim().replace(/\\s+/g, ' ').toLowerCase();\n"
"  const roleOf = (el) => (el.getAttribute('role') || (el.tagName === 'BUTTON' ? 'button' : (el.tagName === 'A' && el.hasAttribute('href') ? 'link' : (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' ? 'textbox' : '')))).toLowerCase();\n"
"  const accName = (el) => normTxt(el.getAttribute('aria-label') || el.innerText || el.textContent || '');\n"
"  const isVis = (el) => {\n"
"    if (!(el instanceof Element)) return false;\n"
"    const cs = getComputedStyle(el);\n"
"    if (cs.display === 'none' || cs.visibility === 'hidden') return false;\n"
"    const r = el.getBoundingClientRect();\n"
"    return r.width > 0 && r.height > 0;\n"
"  };\n"
"  const mobCollapsed = () => { const m = document.querySelector('.mobile-menu-btn'); return !!(m && isVis(m)); };\n"
"  const resolveSemantic = (s) => {\n"
"    const esc = (v) => String(v || '').replace(/\\\\/g, '\\\\\\\\').replace(/\"/g, '\\\\\"');\n"
"    if (s.testId) { const el = document.querySelector('[data-testid=\"' + esc(s.testId) + '\"]'); if (isVis(el)) return { el, by: 'testId' }; }\n"
"    if (s.ariaRole || s.ariaName) {\n"
"      const wantR = normTxt(s.ariaRole), wantN = normTxt(s.ariaName);\n"
"      for (const el of document.querySelectorAll('button,a,input,textarea,[role]')) {\n"
"        if (!isVis(el)) continue;\n"
"        if (wantR && roleOf(el) !== wantR) continue;\n"
"        if (wantN && accName(el) !== wantN) continue;\n"
"        return { el, by: 'aria' };\n"
"      }\n"
"    }\n"
"    if (s.appKey) { const el = document.querySelector('[data-key=\"' + esc(s.appKey) + '\"]'); if (isVis(el)) return { el, by: 'appKey' }; }\n"
"    if (s.selector) { try { const el = document.querySelector(s.selector); if (isVis(el)) return { el, by: 'selector' }; } catch (_) {} }\n"
"    return null;\n"
"  };\n"
"  const emitDomSnap = () => {\n"
"    const txt = (id) => { const e = document.getElementById(id); return e ? (e.textContent || '').trim() : ''; };\n"
"    const oc = parseInt(txt('order-count') || '0', 10) || 0;\n"
"    const vis = [];\n"
"    for (const el of document.querySelectorAll('[data-testid]')) { if (isVis(el)) vis.push('testId=' + el.getAttribute('data-testid')); }\n"
"    post({ kind: 'domSummary', viewportWidth: Math.round(window.innerWidth || 0), orderCount: oc, renderedNote: txt('rendered-note'), committedNote: txt('committed-note'), raceStatus: txt('race-status'), mobileCollapsed: mobCollapsed(), visibleAnchors: vis.slice(0, 16) });\n"
"  };\n"
"  addEventListener('click', (e) => {\n"
"    if (!e.isTrusted || replaying || inspectMode) return;\n"
"    const raw = e.target instanceof Element ? e.target : null;\n"
"    const el = raw && raw.closest ? (raw.closest('[data-testid],button,a,[role]') || raw) : raw;\n"
"    if (!el || el.id === BOX_ID || String(el.id || '').startsWith('__workshop_')) return;\n"
"    const text = (el.innerText || el.textContent || '').trim().replace(/\\s+/g, ' ').slice(0, 80);\n"
"    post({ kind: 'masterClick', testId: el.getAttribute('data-testid') || '', ariaRole: roleOf(el), ariaName: (el.getAttribute('aria-label') || text).slice(0, 80), appKey: el.getAttribute('data-key') || '', selector: selFor(el), tag: el.tagName.toLowerCase(), text });\n"
"  }, true);\n"
"  window.__workshopSendInput = (spec) => {\n"
"    if (!spec || typeof spec !== 'object') return;\n"
"    if (spec.kind === 'option') { window.__workshopSetOption(!!spec.down); return; }\n"
"    if (spec.kind === 'inspectMode') { window.__workshopSetInspectMode(!!spec.on); return; }\n"
"    if (spec.kind === 'domSnapshot') { emitDomSnap(); return; }\n"
"    if (spec.kind === 'semanticClick' || spec.kind === 'semanticType') {\n"
"      const hit = resolveSemantic(spec);\n"
"      const anchor = spec.testId ? ('testId=' + spec.testId) : (spec.ariaName ? ('role=' + (spec.ariaRole || 'any') + ' \"' + spec.ariaName + '\"') : (spec.appKey ? ('key=' + spec.appKey) : (spec.selector || 'unknown')));\n"
"      if (!hit) {\n"
"        post({ kind: 'semanticResult', actionId: spec.actionId || 0, found: false, matchedBy: '', anchor, selector: '', x: 0, y: 0, w: 0, h: 0, viewportWidth: Math.round(window.innerWidth || 0), mobileCollapsed: mobCollapsed() });\n"
"        return;\n"
"      }\n"
"      const el = hit.el, r = el.getBoundingClientRect();\n"
"      replaying = true;\n"
"      try {\n"
"        if (spec.kind === 'semanticClick' && el instanceof HTMLElement) { el.focus(); el.click(); }\n"
"        else if (spec.kind === 'semanticType' && (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement)) {\n"
"          el.focus(); el.value = String(spec.text || ''); el.dispatchEvent(new Event('input', { bubbles: true }));\n"
"        }\n"
"      } finally { replaying = false; }\n"
"      post({ kind: 'semanticResult', actionId: spec.actionId || 0, found: true, matchedBy: hit.by, anchor, selector: selFor(el), x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height), viewportWidth: Math.round(window.innerWidth || 0), mobileCollapsed: mobCollapsed() });\n"
"      setTimeout(emitDomSnap, 350);\n"
"      return;\n"
"    }\n"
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
"    if (spec.kind === 'pinMode') { if (window.__workshopSetPinMode) window.__workshopSetPinMode(!!spec.on); return; }\n"
"    if (spec.kind === 'pin') { if (window.__workshopPinTarget) window.__workshopPinTarget(spec); return; }\n"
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

// Runs isolated in every frame: says of an Esc whether the page took it for itself. It hears of the key before the page does and looks once
// the page is done with it, so nothing in the page can keep the word from getting out. A page that lets go of a dialog may take a moment for that.
static NSString *const STAGE_ESCAPE_JS = @""
"(() => {\n"
"  const OPEN = 'dialog[open], [popover]:popover-open, [role=dialog], [role=alertdialog], [aria-modal=true]';\n"
"  const CLOSES_MS = 300, LATE_MS = 500;\n"
"  let composing = null, ended = -Infinity;\n"
"  const shown = (el) => el.isConnected && el.matches(OPEN) && !el.matches('[data-state=closed], [aria-hidden=true]')\n"
"    && el.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true });\n"
"  addEventListener('compositionstart', (e) => { composing = e.composedPath()[0]; }, true);\n"
"  addEventListener('compositionend', (e) => { composing = null; ended = e.timeStamp; }, true);\n"
"  addEventListener('keydown', (e) => {\n"
"    if (!e.isTrusted || e.repeat || e.metaKey || e.ctrlKey || e.altKey || e.shiftKey || (e.key !== 'Escape' && e.code !== 'Escape')) return;\n"
// An input method may end what it composes just before the page hears of the key; 229 is a key that it took. WebKit goes on composing in a
// field that the page has removed, which would keep every later Esc too.
"    const composed = (composing ? composing.isConnected : e.isComposing || e.keyCode === 229) || e.timeStamp - ended < 50;\n"
"    const dialogs = [...document.querySelectorAll(OPEN)].filter(shown);\n"
"    const field = e.composedPath()[0], searched = field.type === 'search' && field.value;\n"
"    const look = () => {\n"
"      const age = performance.now() - e.timeStamp;\n"
"      const taken = composed || e.defaultPrevented || dialogs.some((el) => !shown(el)) || !!(searched && !field.value);\n"
"      if (!taken && dialogs.length && age < CLOSES_MS) setTimeout(look, 16);\n"
"      else if (age < LATE_MS) window.webkit.messageHandlers.escape.postMessage(taken ? 'taken' : 'free');\n"
"    };\n"
"    const after = new MessageChannel();\n"
"    after.port1.onmessage = look;\n"
"    after.port2.postMessage(0);\n"
"  }, true);\n"
"})();\n";
// A page that says nothing for so long, as an empty or a busy one, doesn't keep the user. Later than LATE_MS, so that no late word counts for the next Esc.
static const int64_t ESCAPE_WAIT_MS = 600;

@interface ShellStage : WKWebView <WKNavigationDelegate, WKScriptMessageHandler>
@property uint64_t host;
@property uint32_t slot;
@property uint16_t ownedPort;
@property NSString *ownedOrigin;
@property uint64_t loadGen;
@property WKNavigation *load;
@property bool loadPending; // a page was asked for and its load hasn't started, so the one on screen is on its way out
@property bool closed;
@property bool pinMode;
@property bool inspectMode;
@property bool catchesEscape; // the stage fills the window: an Esc that the page has no use for goes back
@property NSHashTable<NSEvent *> *escapes; // those that WebKit still has
@property uint64_t escapesSent, escapesAnswered;
- (void)clearOwnedCookiesWithCompletion:(void (^)(void))done;
@end

static NSMutableDictionary<NSString *, ShellStage *> *g_stages;
static NSMutableDictionary<NSString *, NSString *> *g_stage_schedules;
static NSMutableDictionary<NSString *, NSString *> *g_stage_chaos;
static NSMutableDictionary<NSString *, NSString *> *g_stage_owned_origin;
static NSMutableDictionary<NSString *, NSNumber *> *g_stage_zoom;
static NSMutableArray<NSArray *> *g_stage_events;
static id g_flags_monitor;
static bool g_shift_down;

static NSString *stage_key(uint64_t host, uint32_t slot) { return [NSString stringWithFormat:@"%llu/%u", host, slot]; }

// Whether `u` is a page of the World at `origin`. The World's other name is another site: its cookie isn't sent there.
static bool stage_url_is_owned(NSURL *u, NSString *origin) {
    return origin.length > 0 && u.port != nil
        && [origin isEqualToString:[NSString stringWithFormat:@"%@://%@:%@", u.scheme.lowercaseString, u.host.lowercaseString, u.port]];
}

// The schedule a page no World owns may run (D5): marked Foreign, with only its delay and drop rules.
static NSString *stage_schedule_unowned(NSString *schedJson, NSMutableArray *refusedIds) {
    NSData *data = schedJson.length ? [schedJson dataUsingEncoding:NSUTF8StringEncoding] : nil;
    id obj = data ? [NSJSONSerialization JSONObjectWithData:data options:NSJSONReadingMutableContainers error:nil] : nil;
    if (![obj isKindOfClass:NSMutableDictionary.class]) return nil;
    NSMutableArray *kept = [NSMutableArray array];
    id rules = obj[@"rules"];
    for (id rule in [rules isKindOfClass:NSArray.class] ? rules : @[]) {
        if (![rule isKindOfClass:NSDictionary.class]) continue;
        if ([@[@"delay", @"drop"] containsObject:rule[@"action"] ?: @""]) [kept addObject:rule];
        else if ([rule[@"id"] isKindOfClass:NSNumber.class]) [refusedIds addObject:rule[@"id"]];
    }
    obj[@"rules"] = kept;
    obj[@"tier"] = @"Foreign";
    NSData *clean = [NSJSONSerialization dataWithJSONObject:obj options:0 error:nil];
    return clean ? [[NSString alloc] initWithData:clean encoding:NSUTF8StringEncoding] : nil;
}

static bool stage_offscreen_proof_mode(void) {
    const char *env = getenv("CLAWBAN_STAGE_OFFSCREEN"), *drive = getenv("DRIVE_OUT");
    if ((env && env[0] && strcmp(env, "0") != 0) || (drive && drive[0])) return true;
    return NSApp && NSApp.activationPolicy == NSApplicationActivationPolicyProhibited;
}

static void stage_install_scripts(WKUserContentController *ucc, NSString *schedJson, NSString *chaosJson, NSString *ownedOrigin) {
    [ucc removeAllUserScripts];
    NSString *originLiteral = ownedOrigin.length ? [NSString stringWithFormat:@"\"%@\"", ownedOrigin] : @"null";
    NSString *boot = [NSString stringWithFormat:@"window.__workshopBootSchedule = %@; window.__workshopBootChaos = %@; window.__workshopOwnedOrigin = %@;",
        schedJson ?: @"null", chaosJson ?: @"null", originLiteral];
    [ucc addUserScript:[[WKUserScript alloc] initWithSource:boot
        injectionTime:WKUserScriptInjectionTimeAtDocumentStart forMainFrameOnly:YES inContentWorld:WKContentWorld.pageWorld]];
    [ucc addUserScript:[[WKUserScript alloc] initWithSource:STAGE_NET_JS
        injectionTime:WKUserScriptInjectionTimeAtDocumentStart forMainFrameOnly:YES inContentWorld:WKContentWorld.pageWorld]];
    [ucc addUserScript:[[WKUserScript alloc] initWithSource:STAGE_XRAY_JS
        injectionTime:WKUserScriptInjectionTimeAtDocumentStart forMainFrameOnly:YES inContentWorld:workshop_world()]];
    [ucc addUserScript:[[WKUserScript alloc] initWithSource:STAGE_PICK_JS
        injectionTime:WKUserScriptInjectionTimeAtDocumentStart forMainFrameOnly:YES inContentWorld:workshop_world()]];
    [ucc addUserScript:[[WKUserScript alloc] initWithSource:STAGE_ESCAPE_JS
        injectionTime:WKUserScriptInjectionTimeAtDocumentStart forMainFrameOnly:NO inContentWorld:workshop_world()]];
}

@implementation ShellStage
- (void)clearOwnedCookiesWithCompletion:(void (^)(void))done {
    WKHTTPCookieStore *store = self.configuration.websiteDataStore.httpCookieStore;
    [store getAllCookies:^(NSArray<NSHTTPCookie *> *cookies) {
        dispatch_group_t grp = dispatch_group_create();
        for (NSHTTPCookie *c in cookies) {
            if ([c.name hasPrefix:@"__clawban_ws_"]) {
                dispatch_group_enter(grp);
                [store deleteCookie:c completionHandler:^{ dispatch_group_leave(grp); }];
            }
        }
        dispatch_group_notify(grp, dispatch_get_main_queue(), ^{ if (done) done(); });
    }];
}

- (void)webView:(WKWebView *)w decidePolicyForNavigationAction:(WKNavigationAction *)action decisionHandler:(void (^)(WKNavigationActionPolicy))handler {
    (void)w;
    if ((self.pinMode || self.inspectMode) && action.navigationType == WKNavigationTypeLinkActivated) {
        handler(WKNavigationActionPolicyCancel);
        return;
    }
    if (self.ownedPort > 0 && action.targetFrame && action.targetFrame.isMainFrame) {
        NSURL *dest = action.request.URL;
        if (!stage_url_is_owned(dest, self.ownedOrigin)) {
            // Never leak Owned front-door cookies or Owned tier when navigating away to any other host or port.
            NSString *k = stage_key(self.host, self.slot);
            [g_stage_owned_origin removeObjectForKey:k];
            NSString *downgraded = stage_schedule_unowned(g_stage_schedules[k], nil);
            if (downgraded) g_stage_schedules[k] = downgraded;
            self.ownedPort = 0;
            self.ownedOrigin = nil;
            stage_install_scripts(self.configuration.userContentController, g_stage_schedules[k], g_stage_chaos[k], nil);
            // Tell Blood now, not when the page finishes: until then it still believes this page is the World's.
            [self emit:STAGE_LOADED text:dest.absoluteString ?: @""];
            [self clearOwnedCookiesWithCompletion:^{ handler(WKNavigationActionPolicyAllow); }];
            return;
        }
    }
    handler(WKNavigationActionPolicyAllow);
}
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

// The page and its input method get Esc first. WKWebView's own hasMarkedText always says no, so only STAGE_ESCAPE_JS knows who took it.
- (void)keyDown:(NSEvent *)e {
    // WebKit hands the same event back when the page left it alone. The script answers for that one too.
    if (e.keyCode == 53 && [self.escapes containsObject:e]) return;
    NSEventModifierFlags held = e.modifierFlags & (NSEventModifierFlagCommand | NSEventModifierFlagControl | NSEventModifierFlagOption | NSEventModifierFlagShift);
    if (!self.catchesEscape || self.closed || e.keyCode != 53 || held) { [self.escapes removeAllObjects]; [super keyDown:e]; return; }
    if (e.isARepeat) return;
    if (!self.escapes) self.escapes = [NSHashTable hashTableWithOptions:NSPointerFunctionsWeakMemory | NSPointerFunctionsObjectPointerPersonality];
    [self.escapes addObject:e];
    uint64_t mine = ++self.escapesSent;
    __weak ShellStage *weak = self;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, ESCAPE_WAIT_MS * (int64_t)NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
        ShellStage *stage = weak;
        if (!stage || stage.escapesAnswered >= mine) return;
        stage.escapesAnswered = mine;
        [stage leaveByEscape];
    });
    [super keyDown:e];
}

// WebKit's word for an Esc that no text field took. The window would make a key of it again, which WebKit types into the page once more, without end.
- (void)cancelOperation:(id)sender {
    (void)sender;
    if (self.catchesEscape || self.escapes.anyObject) return;
    [self.nextResponder doCommandBySelector:_cmd];
}

- (void)leaveByEscape {
    if (self.closed || !self.catchesEscape) return;
    [self emit:STAGE_ESCAPE text:@""];
    shell_keys_to_blood(self.window);
}

- (void)userContentController:(WKUserContentController *)c didReceiveScriptMessage:(WKScriptMessage *)m {
    (void)c;
    // From any frame: the keyboard may be in one of them.
    if ([m.name isEqualToString:@"escape"]) {
        if (self.escapesAnswered >= self.escapesSent) return;
        self.escapesAnswered++;
        if ([m.body isEqual:@"free"]) [self leaveByEscape];
        return;
    }
    if (self.closed || !m.frameInfo.isMainFrame || ![m.body isKindOfClass:NSString.class]) return;
    if ([m.name isEqualToString:@"xray"]) [self emit:STAGE_NET text:m.body];
    else if ([m.name isEqualToString:@"ours"]) {
        NSString *body = (NSString *)m.body;
        if ([body containsString:@"\"kind\":\"pin\""] || [body containsString:@"\"kind\":\"pinMode\""]) {
            if ([body containsString:@"\"kind\":\"pinMode\""]) self.pinMode = [body containsString:@"\"on\":true"];
            [self emit:STAGE_PIN text:body];
        } else if ([body containsString:@"\"kind\":\"semanticResult\""] || [body containsString:@"\"kind\":\"masterClick\""] || [body containsString:@"\"kind\":\"domSummary\""]) {
            [self emit:STAGE_SEMANTIC text:body];
        } else {
            if ([body containsString:@"\"kind\":\"inspectMode\""]) self.inspectMode = [body containsString:@"\"on\":true"];
            [self emit:STAGE_XRAY text:body];
        }
    }
}

- (void)webView:(WKWebView *)w didFinishNavigation:(WKNavigation *)n {
    (void)w;
    (void)n;
    // Every navigation counts, the page's own too: Blood sets the trust tier from the URL it hears here.
    if (self.closed || self.loadPending) return;
    if (self.inspectMode) shell_page_run(self, workshop_world(), @"() => { if (window.__workshopSetInspectMode) window.__workshopSetInspectMode(true); }", @[], nil);
    [self emit:STAGE_LOADED text:self.URL.absoluteString ?: @""];
}

- (void)webView:(WKWebView *)w didFailNavigation:(WKNavigation *)n withError:(NSError *)error {
    (void)w;
    if (self.closed || self.loadPending) return;
    if ([error.domain isEqualToString:NSURLErrorDomain] && error.code == NSURLErrorCancelled) return;
    if (n != self.load) {
        // The page's own link failed, so the old page is still on screen: say which one that is.
        [self emit:STAGE_LOADED text:self.URL.absoluteString ?: @""];
        return;
    }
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

static void stage_broadcast_xray_key(bool down) {
    NSString *js = down ? @"() => { if (window.__workshopSetOption) window.__workshopSetOption(true); }"
                        : @"() => { if (window.__workshopSetOption) window.__workshopSetOption(false); }";
    for (ShellStage *stage in g_stages.allValues) {
        if (stage.closed || stage.window == nil) continue;
        shell_page_run(stage, workshop_world(), js, @[], nil);
    }
}

// Bare Shift only (no Cmd/Ctrl/Option) so X-Ray never collides with Voice/Hex on Option or ⇧⌘ shortcuts.
static bool stage_is_bare_shift(NSEventModifierFlags flags) {
    NSEventModifierFlags stdMods = flags & (NSEventModifierFlagShift | NSEventModifierFlagControl | NSEventModifierFlagOption | NSEventModifierFlagCommand);
    return stdMods == NSEventModifierFlagShift;
}

static bool stage_handle_flags_changed(NSEventModifierFlags flags) {
    bool down = stage_is_bare_shift(flags);
    if (down == g_shift_down) return false;
    g_shift_down = down;
    if (!g_stages.count) return false;
    stage_broadcast_xray_key(down);
    return true;
}

static void stage_sync_flags_monitor(void) {
    if (g_stages.count > 0 && !g_flags_monitor) {
        g_shift_down = stage_is_bare_shift(NSEvent.modifierFlags);
        g_flags_monitor = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskFlagsChanged handler:^NSEvent *(NSEvent *e) {
            stage_handle_flags_changed(e.modifierFlags);
            return e;
        }];
    } else if (g_stages.count == 0 && g_flags_monitor) {
        [NSEvent removeMonitor:g_flags_monitor];
        g_flags_monitor = nil;
        g_shift_down = false;
    }
}

static void stage_init_once(void) {
    if (g_stages) return;
    g_stages = [NSMutableDictionary new];
    g_stage_schedules = [NSMutableDictionary new];
    g_stage_chaos = [NSMutableDictionary new];
    g_stage_owned_origin = [NSMutableDictionary new];
    g_stage_zoom = [NSMutableDictionary new];
    g_stage_events = [NSMutableArray new];
    [NSNotificationCenter.defaultCenter addObserverForName:NSWindowWillCloseNotification object:nil queue:nil usingBlock:^(NSNotification *n) {
        uint64_t host = shell_host((NSWindow *)n.object);
        if (!host) return;
        for (NSString *k in g_stages.allKeys.copy) {
            ShellStage *stage = g_stages[k];
            if (stage.host != host) continue;
            [stage closeStage];
            [g_stages removeObjectForKey:k];
            [g_stage_schedules removeObjectForKey:k];
            [g_stage_chaos removeObjectForKey:k];
            [g_stage_owned_origin removeObjectForKey:k];
            [g_stage_zoom removeObjectForKey:k];
        }
        stage_sync_flags_monitor();
    }];
}

static bool is_allowed_stage_url(NSURL *url) {
    NSString *scheme = url.scheme.lowercaseString ?: @"";
    return ([scheme isEqualToString:@"http"] || [scheme isEqualToString:@"https"]) && url.host.length > 0;
}

static bool is_valid_world_token(const uint8_t *bytes, size_t len) {
    if (len < 32 || len > 128) return false;
    for (size_t i = 0; i < len; i++) {
        uint8_t c = bytes[i];
        bool ok = (c >= '0' && c <= '9') || (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '-' || c == '_';
        if (!ok) return false;
    }
    return true;
}

static ShellStage *ensure_stage(uint64_t host, uint32_t slot, NSString *k) {
    ShellStage *stage = g_stages[k];
    if (!stage) {
        WKWebViewConfiguration *cfg = [WKWebViewConfiguration new];
        // Fresh non-persistent store per slot gives 100% cookie & localStorage isolation between Split personas (Spike 2).
        cfg.websiteDataStore = WKWebsiteDataStore.nonPersistentDataStore;
        WKUserContentController *ucc = cfg.userContentController;
        stage_install_scripts(ucc, g_stage_schedules[k], g_stage_chaos[k], g_stage_owned_origin[k]);

        stage = [[ShellStage alloc] initWithFrame:NSMakeRect(0, 0, 800, 600) configuration:cfg];
        stage.host = host;
        stage.slot = slot;
        stage.navigationDelegate = stage;
        if (@available(macOS 11.0, *)) {
            NSNumber *z = g_stage_zoom[k];
            if (z) stage.pageZoom = z.doubleValue;
        }
        if (@available(macOS 13.3, *)) stage.inspectable = YES;
        // Only disable window occlusion detection in explicit offscreen capture / headless proof mode.
        if (stage_offscreen_proof_mode()) {
            SEL occSel = NSSelectorFromString(@"_setWindowOcclusionDetectionEnabled:");
            if ([stage respondsToSelector:occSel]) ((void (*)(id, SEL, BOOL))objc_msgSend)(stage, occSel, NO);
        }

        [ucc addScriptMessageHandler:stage contentWorld:WKContentWorld.pageWorld name:@"xray"];
        [ucc addScriptMessageHandler:stage contentWorld:workshop_world() name:@"ours"];
        [ucc addScriptMessageHandler:stage contentWorld:workshop_world() name:@"escape"];
        g_stages[k] = stage;
        stage_sync_flags_monitor();
        shell_slot_put(host, slot, stage);
    }
    return stage;
}

uint64_t shell_stage_open(uint64_t host, uint32_t slot, const uint8_t *url_bytes, size_t len) {
    stage_init_once();
    NSString *raw = stage_text(url_bytes, len);
    NSURL *url = [NSURL URLWithString:raw];
    if (!url || !is_allowed_stage_url(url)) return 0;

    NSString *k = stage_key(host, slot);
    [g_stage_owned_origin removeObjectForKey:k];
    NSString *downgraded = stage_schedule_unowned(g_stage_schedules[k], nil);
    if (downgraded) g_stage_schedules[k] = downgraded;
    ShellStage *prev = g_stages[k];
    bool catches = prev.catchesEscape;
    if (prev && prev.ownedPort > 0) {
        // Isolate Owned -> Foreign with a fresh nonPersistentDataStore so zero Owned cookies/storage survive.
        [prev closeStage];
        [g_stages removeObjectForKey:k];
    }
    ShellStage *stage = ensure_stage(host, slot, k);
    stage.catchesEscape = catches;
    stage.ownedPort = 0;
    stage.ownedOrigin = nil;
    stage_install_scripts(stage.configuration.userContentController, g_stage_schedules[k], g_stage_chaos[k], nil);
    uint64_t gen = ++stage.loadGen;
    stage.loadPending = true;
    [stage clearOwnedCookiesWithCompletion:^{
        if (!stage.closed && stage.loadGen == gen) {
            stage.loadPending = false;
            stage.load = [stage loadRequest:[NSURLRequest requestWithURL:url]];
        }
    }];
    return (uint64_t)(__bridge void *)stage;
}

// Opens an Owned World behind `localhost:<front-door>` or `127.0.0.1:<front-door>`, authenticating via an `HttpOnly; SameSite=Strict` cookie
// injected into the stage's isolated `WKWebsiteDataStore.httpCookieStore` + initial bootstrap header (never URL query tokens,
// and strictly refused for non-loopback / Foreign origins).
uint64_t shell_stage_open_owned(uint64_t host, uint32_t slot, const uint8_t *url_bytes, size_t len,
                                const uint8_t *token_bytes, size_t token_len) {
    stage_init_once();
    if (!is_valid_world_token(token_bytes, token_len)) return 0;
    NSString *raw = stage_text(url_bytes, len);
    NSURL *url = [NSURL URLWithString:raw];
    if (!url || ![url.scheme.lowercaseString isEqualToString:@"http"] || ![@[@"localhost", @"127.0.0.1"] containsObject:url.host ?: @""]) return 0;
    unsigned int port = url.port.unsignedIntValue;
    if (port < 1024 || port > 65535 || port == 47821) return 0;

    NSString *k = stage_key(host, slot);
    NSString *origin = [NSString stringWithFormat:@"http://%@:%u", url.host, port];
    NSString *token = stage_text(token_bytes, token_len);
    g_stage_owned_origin[k] = origin;

    ShellStage *prev = g_stages[k];
    bool catches = prev.catchesEscape;
    if (prev && prev.ownedPort != (uint16_t)port) {
        // Fresh nonPersistentDataStore per World so cookies, which are scoped to the host and not the port, never leak between World A and World B.
        [prev closeStage];
        [g_stages removeObjectForKey:k];
    }
    ShellStage *stage = ensure_stage(host, slot, k);
    stage.catchesEscape = catches;
    stage.ownedPort = (uint16_t)port;
    stage.ownedOrigin = origin;
    stage_install_scripts(stage.configuration.userContentController, g_stage_schedules[k], g_stage_chaos[k], origin);

    NSString *setCookie = [NSString stringWithFormat:@"__clawban_ws_%u=%@; Path=/; HttpOnly; SameSite=Strict", port, token];
    NSArray<NSHTTPCookie *> *cookies = [NSHTTPCookie cookiesWithResponseHeaderFields:@{ @"Set-Cookie": setCookie } forURL:url];
    NSMutableURLRequest *req = [NSMutableURLRequest requestWithURL:url];
    [req setValue:token forHTTPHeaderField:@"X-Clawban-World-Token"];

    uint64_t gen = ++stage.loadGen;
    stage.loadPending = true;
    [stage clearOwnedCookiesWithCompletion:^{
        if (stage.closed || stage.loadGen != gen) return;
        WKHTTPCookieStore *store = stage.configuration.websiteDataStore.httpCookieStore;
        if (cookies.count > 0) {
            [store setCookie:cookies.firstObject completionHandler:^{
                if (stage.closed || stage.loadGen != gen) return;
                stage.loadPending = false;
                stage.load = [stage loadRequest:req];
            }];
        } else {
            stage.loadPending = false;
            stage.load = [stage loadRequest:req];
        }
    }];
    return (uint64_t)(__bridge void *)stage;
}

void shell_stage_inspect_at(uint64_t host, uint32_t slot, double x, double y) {
    ShellStage *stage = g_stages[stage_key(host, slot)];
    if (!stage) return;
    shell_page_run(stage, workshop_world(), @"(x, y) => { if (window.__workshopInspectAt) window.__workshopInspectAt(x, y); }", @[@(x), @(y)], nil);
}

void shell_stage_send_input(uint64_t host, uint32_t slot, const uint8_t *json, size_t len) {
    ShellStage *stage = g_stages[stage_key(host, slot)];
    if (!stage) return;
    shell_page_run(stage, workshop_world(), @"(json) => { if (window.__workshopSendInput) window.__workshopSendInput(JSON.parse(json)); }", @[stage_text(json, len)], nil);
}

void shell_stage_set_schedule(uint64_t host, uint32_t slot, const uint8_t *json, size_t len) {
    stage_init_once();
    NSString *clean = canonical_json_object(stage_text(json, len));
    if (!clean) return;
    NSString *k = stage_key(host, slot);
    ShellStage *stage = g_stages[k];
    // The screen's word isn't enough: the page on this stage has to be the World's own, or still about to load it.
    bool owned = stage.ownedPort > 0 && (stage.loadPending || !stage.URL || stage_url_is_owned(stage.URL, stage.ownedOrigin));
    if (!owned) {
        NSMutableArray *refused = [NSMutableArray array];
        clean = stage_schedule_unowned(clean, refused);
        if (!clean) return;
        for (NSNumber *rule in refused) {
            [stage emit:STAGE_NET text:[NSString stringWithFormat:@"{\"kind\":\"refused\",\"ruleId\":%@,\"tier\":\"Foreign\",\"method\":\"\",\"url\":\"\","
                "\"reason\":\"Clawban didn't start this site, so it won't send a request twice or hold it. Look, delay and drop work.\"}", rule]];
        }
    }
    g_stage_schedules[k] = clean;
    if (!stage) return;
    stage_install_scripts(stage.configuration.userContentController, clean, g_stage_chaos[k], g_stage_owned_origin[k]);
    shell_page_run(stage, WKContentWorld.pageWorld, @"(json) => { if (window.__workshopApplySchedule) window.__workshopApplySchedule(JSON.parse(json)); }", @[clean], nil);
}

void shell_stage_set_chaos(uint64_t host, uint32_t slot, const uint8_t *json, size_t len) {
    stage_init_once();
    NSString *clean = canonical_json_object(stage_text(json, len));
    if (!clean) return;
    NSString *k = stage_key(host, slot);
    g_stage_chaos[k] = clean;
    ShellStage *stage = g_stages[k];
    if (!stage) return;
    stage_install_scripts(stage.configuration.userContentController, g_stage_schedules[k], clean, g_stage_owned_origin[k]);
    shell_page_run(stage, WKContentWorld.pageWorld, @"(json) => { if (window.__workshopApplyChaos) window.__workshopApplyChaos(JSON.parse(json)); }", @[clean], nil);
}

void shell_stage_set_pin_mode(uint64_t host, uint32_t slot, uint64_t on) {
    ShellStage *stage = g_stages[stage_key(host, slot)];
    if (!stage) return;
    stage.pinMode = (on != 0);
    NSString *js = stage.pinMode ? @"() => { if (window.__workshopSetPinMode) window.__workshopSetPinMode(true); }"
                                 : @"() => { if (window.__workshopSetPinMode) window.__workshopSetPinMode(false); }";
    shell_page_run(stage, workshop_world(), js, @[], nil);
}

void shell_stage_set_inspect_mode(uint64_t host, uint32_t slot, uint64_t on) {
    ShellStage *stage = g_stages[stage_key(host, slot)];
    if (!stage) return;
    stage.inspectMode = (on != 0);
    NSString *js = stage.inspectMode ? @"() => { if (window.__workshopSetInspectMode) window.__workshopSetInspectMode(true); }"
                                     : @"() => { if (window.__workshopSetInspectMode) window.__workshopSetInspectMode(false); }";
    shell_page_run(stage, workshop_world(), js, @[], nil);
}

void shell_stage_catch_escape(uint64_t host, uint32_t slot, uint64_t on) {
    ShellStage *stage = g_stages[stage_key(host, slot)];
    stage.catchesEscape = on != 0;
    stage.escapesAnswered = stage.escapesSent;
}

void shell_stage_option(uint64_t host, uint32_t slot, uint64_t down) {
    ShellStage *stage = g_stages[stage_key(host, slot)];
    if (!stage) return;
    NSString *js = down ? @"() => { if (window.__workshopSetOption) window.__workshopSetOption(true); }"
                        : @"() => { if (window.__workshopSetOption) window.__workshopSetOption(false); }";
    shell_page_run(stage, workshop_world(), js, @[], nil);
}

void shell_stage_set_zoom(uint64_t host, uint32_t slot, double zoom) {
    stage_init_once();
    double clamped = zoom < 0.25 ? 0.25 : (zoom > 2.0 ? 2.0 : zoom);
    NSString *k = stage_key(host, slot);
    g_stage_zoom[k] = @(clamped);
    ShellStage *stage = g_stages[k];
    if (!stage) return;
    if (@available(macOS 11.0, *)) stage.pageZoom = clamped;
}

double shell_stage_get_zoom(uint64_t host, uint32_t slot) {
    ShellStage *stage = g_stages[stage_key(host, slot)];
    if (!stage) return 1.0;
    if (@available(macOS 11.0, *)) return stage.pageZoom;
    return 1.0;
}

void shell_stage_close(uint64_t host, uint32_t slot) {
    @autoreleasepool {
        NSString *k = stage_key(host, slot);
        ShellStage *stage = g_stages[k];
        [g_stage_schedules removeObjectForKey:k];
        [g_stage_chaos removeObjectForKey:k];
        [g_stage_owned_origin removeObjectForKey:k];
        [g_stage_zoom removeObjectForKey:k];
        if (!stage) return;
        [stage closeStage];
        [g_stages removeObjectForKey:k];
        stage_sync_flags_monitor();
    }
    shell_wake();
}

void shell_stage_close_all(void) {
    @autoreleasepool {
        for (NSString *k in g_stages.allKeys.copy) {
            [g_stages[k] closeStage];
            [g_stages removeObjectForKey:k];
        }
        [g_stage_schedules removeAllObjects];
        [g_stage_chaos removeAllObjects];
        [g_stage_owned_origin removeAllObjects];
        [g_stage_zoom removeAllObjects];
        stage_sync_flags_monitor();
    }
    shell_wake();
}

uint64_t shell_stage_offscreen_mode(void) { return stage_offscreen_proof_mode() ? 1 : 0; }
uint64_t shell_stage_flags_changed(uint64_t flags) { stage_init_once(); return stage_handle_flags_changed((NSEventModifierFlags)flags) ? 1 : 0; }
uint64_t shell_stage_has_flags_monitor(void) { return g_flags_monitor != nil ? 1 : 0; }
uint64_t shell_stage_store_id(uint64_t host, uint32_t slot) { ShellStage *s = g_stages[stage_key(host, slot)]; return s ? (uint64_t)(__bridge void *)s.configuration.websiteDataStore : 0; }
uint64_t shell_stage_schedule_is_foreign(uint64_t host, uint32_t slot) { NSString *s = g_stage_schedules[stage_key(host, slot)]; return (s && [s containsString:@"\"tier\":\"Foreign\""]) ? 1 : 0; }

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
