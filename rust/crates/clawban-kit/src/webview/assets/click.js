(() => {
  // On the window, in the capture phase and before the page's first script, so nothing of the page's comes before it.
  // Only what the user or VoiceOver does is trusted: neither `click()` nor an event a script made up is.
  const say = isNew => { try { window.webkit.messageHandlers.clawbanClick.postMessage(isNew) } catch (_) {} };
  const presses = e => e.isTrusted && (e.key === 'Enter' || e.key === ' ');
  let said = false, held = false;
  addEventListener('click', e => {
    if (!e.isTrusted) return;
    // It may be a key's that was already told, or come right after another from the label around it.
    say(!said && (e.detail > 0 || !held));
    said = true;
    setTimeout(() => { said = false });
  }, true);
  addEventListener('keydown', e => { if (presses(e) && !e.repeat) { held = true; say(true) } }, true);
  // Space clicks after it is up.
  addEventListener('keyup', e => { if (presses(e)) setTimeout(() => { held = false }) }, true);
})();
