(() => {
  let at = null, last = '';
  // What scrolls by itself inside the page keeps the wheel while it can use it.
  const inner = el => { const y = getComputedStyle(el).overflowY; return y === 'auto' || y === 'scroll' };
  function tell() {
    const root = document.scrollingElement || document.documentElement;
    let up = false, down = false;
    const add = el => {
      up = up || el.scrollTop > 0;
      down = down || el.scrollTop + el.clientHeight < el.scrollHeight - 1;
    };
    for (let el = at; el instanceof Element && el !== document.body && el !== root; el = el.parentElement)
      if (inner(el)) add(el);
    if (getComputedStyle(document.documentElement).overflowY !== 'hidden') add(root);
    const now = up + ',' + down;
    if (now === last) return;
    last = now;
    try { window.webkit.messageHandlers.clawbanRoom.postMessage({ up, down }) } catch (_) {}
  }
  addEventListener('mousemove', e => { at = e.target; tell() }, true);
  addEventListener('scroll', tell, true);
  addEventListener('resize', tell);
  addEventListener('load', tell);
  const sizes = new ResizeObserver(tell);
  for (const el of [document.documentElement, document.body]) if (el) sizes.observe(el);
  tell();
})();
