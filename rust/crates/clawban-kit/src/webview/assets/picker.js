(() => {
  if (window.__clawbanPicker) return; window.__clawbanPicker = true;
  const ACCENT = '{{accent}}';
  const post = m => { try { window.webkit.messageHandlers.clawbanPick.postMessage(m) } catch (_) {} };
  const INLINE = new Set(['span','b','strong','em','i','u','code','small','abbr','mark','sub','sup','label','tspan','time','s']);
  const SHAPE = new Set(['path','rect','circle','ellipse','line','polyline','polygon','text','tspan','use','image']);
  let box = null, tag = null, last = null;
  const area = el => { const r = el.getBoundingClientRect(); return r.width * r.height; };
  const huge = el => area(el) > innerWidth * innerHeight * 0.7;
  function ensure() {
    if (box) return;
    box = document.createElement('div');
    box.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483647;display:none;border-radius:6px;'
      + 'border:2px solid ' + ACCENT + ';background:color-mix(in srgb,' + ACCENT + ' 12%,transparent);'
      + 'box-shadow:0 0 0 4px color-mix(in srgb,' + ACCENT + ' 22%,transparent)';
    tag = document.createElement('div');
    tag.textContent = 'Click to ask about this';
    tag.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483647;display:none;white-space:nowrap;'
      + 'font:600 11.5px -apple-system,system-ui,sans-serif;color:#fff;padding:3px 8px;border-radius:6px;background:' + ACCENT;
    document.documentElement.append(box, tag);
  }
  function pick(t) {
    if (!(t instanceof Element) || t === box || t === tag) return null;
    if (t.closest('a[href]')) return null;
    const marked = t.closest('[data-ask],[data-node],[data-id]');
    if (marked && !huge(marked)) return marked;
    let el = t;
    if (el instanceof SVGElement) {
      while (el.parentElement && SHAPE.has(el.tagName.toLowerCase())) {
        const p = el.parentElement;
        if (p.tagName.toLowerCase() !== 'g' || huge(p) || p.querySelectorAll('text').length > 6) break;
        el = p;
      }
      return el;
    }
    while (el.parentElement && INLINE.has(el.tagName.toLowerCase()) && el.parentElement !== document.body) el = el.parentElement;
    if (el === document.body || el === document.documentElement) return null;
    return el;
  }
  function textOf(el) {
    const named = el.getAttribute('data-ask') || el.getAttribute('aria-label') || el.getAttribute('title');
    let s = named;
    if (!s) {
      if (el instanceof SVGElement) {
        const texts = el.tagName.toLowerCase() === 'text' ? [el] : Array.from(el.querySelectorAll('text'));
        s = texts.map(t => t.textContent).join(' ');
      } else s = el.innerText || el.textContent || '';
    }
    s = s.replace(/\s+/g, ' ').trim();
    return s.length > 280 ? s.slice(0, 279) + '…' : s;
  }
  function selectorOf(el) {
    const parts = [];
    for (let e = el; e && e.nodeType === 1 && parts.length < 5; e = e.parentElement) {
      const name = e.tagName.toLowerCase();
      if (name === 'html' || name === 'body') break;
      if (e.id) { parts.unshift(name + '#' + CSS.escape(e.id)); break; }
      let p = name;
      const cls = (e.getAttribute('class') || '').trim().split(/\s+/)[0];
      if (cls) p += '.' + CSS.escape(cls);
      const parent = e.parentElement;
      if (parent) {
        const same = Array.from(parent.children).filter(c => c.tagName === e.tagName);
        if (same.length > 1) p += ':nth-of-type(' + (same.indexOf(e) + 1) + ')';
      }
      parts.unshift(p);
    }
    return parts.join(' > ');
  }
  function show(el) {
    ensure();
    if (!el) { box.style.display = 'none'; tag.style.display = 'none'; return; }
    const r = el.getBoundingClientRect();
    Object.assign(box.style, { display: 'block', left: (r.left - 3) + 'px', top: (r.top - 3) + 'px',
                               width: (r.width + 6) + 'px', height: (r.height + 6) + 'px' });
    tag.style.display = 'block';
    tag.style.left = Math.max(4, Math.min(r.left, innerWidth - tag.offsetWidth - 4)) + 'px';
    tag.style.top = (r.top - 26 < 2 ? r.bottom + 6 : r.top - 26) + 'px';
  }
  addEventListener('mousemove', e => { last = e.target; show(e.metaKey ? pick(e.target) : null); }, true);
  addEventListener('keydown', e => { if (e.key === 'Meta' && last) show(pick(last)); }, true);
  addEventListener('keyup', e => { if (e.key === 'Meta') show(null); }, true);
  addEventListener('scroll', () => show(null), true);
  addEventListener('blur', () => show(null));
  document.addEventListener('mouseleave', () => show(null));
  addEventListener('click', e => {
    if (!e.isTrusted || !e.metaKey) return;
    const el = pick(e.target);
    if (!el) return;
    e.preventDefault(); e.stopPropagation();
    post({ type: 'pick', text: textOf(el), selector: selectorOf(el), tag: el.tagName.toLowerCase() });
    show(null);
  }, true);
  // ⌘ pressed or let go while the page doesn't have focus: the app tells us.
  window.__clawbanCommand = down => { if (!down) show(null); else if (last) show(pick(last)); };
})();
