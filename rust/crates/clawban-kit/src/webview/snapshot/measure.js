function (selector) {
  const root = document.documentElement, body = document.body;
  let part = null;
  if (selector) {
    try {
      const r = document.querySelector(selector).getBoundingClientRect();
      part = [r.left + scrollX, r.top + scrollY, r.width, r.height];
    } catch (_) {}
  }
  const height = root.scrollHeight > innerHeight || !body
    ? root.scrollHeight : body.getBoundingClientRect().bottom + scrollY;
  return { busy: window.__clawbanBusy ? window.__clawbanBusy() : 0, height: Math.ceil(height), part };
}
