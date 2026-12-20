/* NASAQ runtime: language (EN/AR), theme, notifier. No dependencies.
   Load nasaq.icons.js first if you use icons. */
(function () {
  const root = document.documentElement;
  const store = {
    get(k) { try { return localStorage.getItem(k); } catch (e) { return null; } },
    set(k, v) { try { localStorage.setItem(k, v); } catch (e) { /* storage unavailable: preference lasts for this page only */ } },
  };
  const emit = (name, detail) => document.dispatchEvent(new CustomEvent(name, { detail }));

  /* ---------- Language ----------
     Mark up text as <span data-ar="نص">Text</span>. The English stays in the HTML;
     Arabic lives in data-ar. Attributes: data-ar-placeholder, data-ar-aria-label, data-ar-title. */
  function setLang(lang) {
    lang = lang === 'ar' ? 'ar' : 'en';
    root.lang = lang; root.dir = lang === 'ar' ? 'rtl' : 'ltr';
    document.querySelectorAll('[data-ar]').forEach((el) => {
      if (el.dataset.en === undefined) el.dataset.en = el.textContent;
      el.textContent = lang === 'ar' ? el.dataset.ar : el.dataset.en;
    });
    ['placeholder', 'aria-label', 'title'].forEach((attr) => {
      const key = 'ar' + attr.replace(/(^|-)(\w)/g, (m, a, b) => b.toUpperCase());      // arPlaceholder, arAriaLabel
      document.querySelectorAll(`[data-ar-${attr}]`).forEach((el) => {
        const enKey = 'en' + key.slice(2);
        if (el.dataset[enKey] === undefined) el.dataset[enKey] = el.getAttribute(attr) || '';
        el.setAttribute(attr, lang === 'ar' ? el.dataset[key] : el.dataset[enKey]);
      });
    });
    store.set('nasaq.lang', lang);
    emit('nasaq:lang', { lang });
  }
  const t = (en, ar) => (root.lang === 'ar' && ar ? ar : en);

  /* ---------- Theme ---------- */
  function setTheme(theme) {
    theme = theme === 'light' ? 'light' : 'dark';
    root.dataset.theme = theme;
    store.set('nasaq.theme', theme);
    emit('nasaq:theme', { theme });
  }

  /* ---------- Notifier ----------
     Nasaq.notify({ title, message, type: 'success'|'info'|'warning'|'danger'|'loading'|'neutral',
                    duration: 5000 (0 = stays), action: { label, onClick } })
     Returns { update(options), dismiss() }. */
  const GLYPH = { success: 'check', info: 'info', warning: 'warning', danger: 'close', neutral: 'bell' };
  let host;
  function hostEl() {
    if (!host) {
      host = document.createElement('div');
      host.className = 'n-toasts';
      host.setAttribute('role', 'region');
      host.setAttribute('aria-label', 'Notifications');
      document.body.appendChild(host);
    }
    host.dataset.position = window.matchMedia('(max-width: 640px)').matches ? 'top' : 'bottom';
    return host;
  }
  function notify(opts) {
    const el = document.createElement('div');
    let timer = null, remaining = 0, started = 0, state = {};
    function paint(o) {
      state = Object.assign({ type: 'neutral', duration: 5000 }, state, o);
      const { type, title, message, action } = state;
      const loading = type === 'loading';
      if (loading) state.duration = 0;
      el.className = `n-toast n-toast--${type}`;
      el.setAttribute('role', type === 'danger' ? 'alert' : 'status');
      el.style.setProperty('--_dur', state.duration + 'ms');
      el.innerHTML =
        `<div class="n-toast__glyph">${loading ? '<span class="n-spinner"></span>'
          : (state.duration ? '<svg class="n-toast__ring" viewBox="0 0 32 32"><circle class="track" cx="16" cy="16" r="14"/><circle class="bar" cx="16" cy="16" r="14"/></svg>' : '')
            + `<i class="n-icon" data-icon="${GLYPH[type] || 'bell'}"></i>`}</div>
         <div class="n-toast__body"><div class="n-toast__title"></div>${message ? '<div class="n-toast__msg"></div>' : ''}
           ${action ? '<div class="n-toast__actions"><button class="n-btn n-btn--sm n-btn--soft" type="button"></button></div>' : ''}</div>
         <button class="n-toast__close" type="button" aria-label="${t('Dismiss', 'إغلاق')}"><i class="n-icon n-icon--sm" data-icon="close"></i></button>`;
      el.querySelector('.n-toast__title').textContent = title || '';
      if (message) el.querySelector('.n-toast__msg').textContent = message;
      if (action) {
        const b = el.querySelector('.n-toast__actions button');
        b.textContent = action.label;
        b.onclick = () => { if (action.onClick) action.onClick(); dismiss(); };
      }
      el.querySelector('.n-toast__close').onclick = dismiss;
      if (window.NasaqIcons) window.NasaqIcons.render(el);
      clearTimeout(timer); remaining = state.duration;
      if (remaining) run();
    }
    function run() { started = Date.now(); timer = setTimeout(dismiss, remaining); }
    function pause() { if (!timer) return; clearTimeout(timer); timer = null; remaining -= Date.now() - started; }
    function resume() { if (!timer && state.duration && remaining > 0) run(); }
    function dismiss() {
      clearTimeout(timer);
      if (!el.isConnected || el.classList.contains('is-leaving')) return;
      el.classList.add('is-leaving');
      const gone = () => el.remove();
      el.addEventListener('animationend', gone, { once: true });
      setTimeout(gone, 400);
    }
    el.addEventListener('mouseenter', pause); el.addEventListener('mouseleave', resume);
    el.addEventListener('focusin', pause); el.addEventListener('focusout', resume);
    paint(opts || {});
    const h = hostEl();
    h.appendChild(el);
    while (h.children.length > 4) h.firstElementChild.remove();   // never stack more than four
    emit('nasaq:notify', state);
    return { update: paint, dismiss, element: el };
  }
  ['success', 'info', 'warning', 'danger', 'loading'].forEach((type) => {
    notify[type] = (title, message, extra) => notify(Object.assign({ type, title, message }, extra));
  });

  /* Bell badge: <button class="n-btn n-btn--icon n-bell" data-count="0">…<span class="n-count"></span></button> */
  function ring(bell, count) {
    if (!bell) return;
    bell.dataset.count = count;
    const badge = bell.querySelector('.n-count');
    if (badge) badge.textContent = count > 9 ? '9+' : count;
    bell.classList.remove('is-ringing'); void bell.offsetWidth; bell.classList.add('is-ringing');
  }

  /* ---------- Boot ---------- */
  function init() {
    setTheme(store.get('nasaq.theme') || root.dataset.theme || 'dark');
    setLang(store.get('nasaq.lang') || root.lang || 'en');
    if (window.NasaqIcons) window.NasaqIcons.render();
    document.addEventListener('click', (e) => {
      const el = e.target.closest('[data-nasaq-lang],[data-nasaq-theme]');
      if (!el) return;
      if (el.dataset.nasaqLang !== undefined) setLang(el.dataset.nasaqLang === 'toggle' ? (root.lang === 'ar' ? 'en' : 'ar') : el.dataset.nasaqLang);
      if (el.dataset.nasaqTheme !== undefined) setTheme(el.dataset.nasaqTheme === 'toggle' ? (root.dataset.theme === 'dark' ? 'light' : 'dark') : el.dataset.nasaqTheme);
    });
  }
  window.Nasaq = { setLang, setTheme, notify, ring, t, init };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init); else init();
})();
