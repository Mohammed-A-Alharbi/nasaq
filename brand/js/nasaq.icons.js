/* NASAQ icon set. 24px grid, 1.75 stroke, round caps and joins, no fills.
   Add new icons here; `node tools/export-icons.mjs` regenerates assets/icons/. */
(function (root) {
  const c = (x, y, r) => `<circle cx="${x}" cy="${y}" r="${r}"/>`;
  const p = (d) => `<path d="${d}"/>`;
  const dot = (x, y) => `<path d="M${x} ${y}h.01" stroke-width="2.6"/>`;
  const ICONS = {
    /* navigation */
    home: p('M4 11.2 12 4l8 7.2') + p('M6 9.8V19a1 1 0 0 0 1 1h3.5v-5h3v5H17a1 1 0 0 0 1-1V9.8'),
    runs: c(12, 12, 8.5) + p('M10 8.6v6.8l5.4-3.4z'),
    tasks: c(6, 6, 2.5) + c(18, 12, 2.5) + c(6, 18, 2.5) + p('M8.5 6H12a3 3 0 0 1 3 3v.6') + p('M8.5 18H12a3 3 0 0 0 3-3v-.6'),
    repo: p('M5 5.5A2.5 2.5 0 0 1 7.5 3H19v14.5H7.5A2.5 2.5 0 0 0 5 20') + p('M5 5.5V20a1 1 0 0 0 1 1h13') + p('M9 7.5h6'),
    terminal: '<rect x="3" y="4.5" width="18" height="15" rx="3.5"/>' + p('m7.5 9.5 3 2.5-3 2.5') + p('M13 15h3.5'),
    code: p('m8.5 7-5 5 5 5') + p('m15.5 7 5 5-5 5') + p('m13.5 5-3 14'),
    branch: c(7, 5.5, 2.25) + c(7, 18.5, 2.25) + c(17, 8.5, 2.25) + p('M7 7.8v8.4') + p('M17 10.8c0 3.2-3 4-6 4.2-2 .1-4 .7-4 1.4'),
    diff: p('M12 4.5v7') + p('M8.5 8h7') + p('M8.5 17.5h7') + '<rect x="4" y="2.5" width="16" height="19" rx="3.5"/>',
    checkpoint: p('M4.5 12a7.5 7.5 0 1 0 2.3-5.4') + p('M4 4.5v4h4') + p('M12 8.5V12l2.5 1.5'),
    sandbox: p('M12 3 20 7.5v9L12 21l-8-4.5v-9z') + p('M4 7.5 12 12l8-4.5') + p('M12 12v9'),
    shield: p('M12 3 19 5.5V11c0 4.5-2.9 8-7 10-4.1-2-7-5.5-7-10V5.5z') + p('m9 12 2.2 2.2L15 10.4'),
    key: c(8, 15, 4) + p('m11 12.2 8.5-8.2') + p('m16 7.5 2.5 2.5') + p('m18.5 5 1.5 1.5'),
    route: c(6, 18, 2.5) + c(18, 6, 2.5) + p('M8.5 18H14a3.5 3.5 0 0 0 0-7h-4a3.5 3.5 0 0 1 0-7h5.5'),
    agent: '<rect x="4.5" y="8" width="15" height="11.5" rx="4"/>' + p('M12 8V4.5') + p('M9.5 13v1.5') + p('M14.5 13v1.5') + p('M2.5 13v2') + p('M21.5 13v2'),
    memory: '<rect x="6" y="6" width="12" height="12" rx="3"/>' + p('M9.5 3v3') + p('M14.5 3v3') + p('M9.5 18v3') + p('M14.5 18v3') + p('M3 9.5h3') + p('M3 14.5h3') + p('M18 9.5h3') + p('M18 14.5h3'),
    test: p('M9.5 3h5') + p('M10.5 3v6L5 18.5A1.7 1.7 0 0 0 6.5 21h11a1.7 1.7 0 0 0 1.5-2.5L13.5 9V3') + p('M7.8 14.5h8.4'),
    play: p('M8 5.5v13l10.5-6.5z'),
    pause: p('M8.5 5.5v13') + p('M15.5 5.5v13'),
    stop: '<rect x="6" y="6" width="12" height="12" rx="3"/>',
    folder: p('M3.5 7a2 2 0 0 1 2-2h4l2 2.5h7a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z'),
    file: p('M7 3h7l5 5v11a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z') + p('M14 3v5h5'),
    wallet: '<rect x="3" y="6" width="18" height="13.5" rx="3.5"/>' + p('M3 10.5h18') + p('M15.5 15h2'),
    /* actions */
    search: c(11, 11, 6.5) + p('m16 16 4.5 4.5'),
    plus: p('M12 5v14') + p('M5 12h14'),
    minus: p('M5 12h14'),
    close: p('m6 6 12 12') + p('M18 6 6 18'),
    check: p('m5 12.5 4.5 4.5L19 7.5'),
    edit: p('m4 20 1-4.5L16.5 4a2.12 2.12 0 0 1 3 3L8 18.5z') + p('m14.5 6 3 3'),
    trash: p('M4.5 7h15') + p('M9.5 7V4.5h5V7') + p('m6.5 7 1 13h9l1-13') + p('M10 11v5.5') + p('M14 11v5.5'),
    copy: '<rect x="8.5" y="8.5" width="12" height="12" rx="2.5"/>' + p('M15.5 8.5V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v7.5a2 2 0 0 0 2 2h2.5'),
    download: p('M12 4v11') + p('m7.5 11 4.5 4.5 4.5-4.5') + p('M5 20h14'),
    upload: p('M12 15.5v-11') + p('M7.5 9 12 4.5 16.5 9') + p('M5 20h14'),
    share: p('M12 15V4') + p('m8 8 4-4 4 4') + p('M6 12v6a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2v-6'),
    print: p('M7 8V4h10v4') + p('M7 17H5a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2') + p('M7 14h10v6H7z'),
    send: p('M12 19V5') + p('m6 11 6-6 6 6'),
    filter: p('M4 6.5h16') + p('M7 12h10') + p('M10 17.5h4'),
    settings: p('M4 7h9') + p('M19 7h1') + p('M4 17h1') + p('M11 17h9') + c(16, 7, 2.5) + c(8, 17, 2.5),
    more: dot(5.5, 12) + dot(12, 12) + dot(18.5, 12),
    grip: dot(9, 6) + dot(15, 6) + dot(9, 12) + dot(15, 12) + dot(9, 18) + dot(15, 18),
    menu: p('M4 7h16') + p('M4 12h16') + p('M4 17h10'),
    sidebar: '<rect x="3.5" y="4.5" width="17" height="15" rx="3"/>' + p('M9.5 4.5v15'),
    link: p('M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1') + p('M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1'),
    sparkle: p('m11 4 1.8 5.2L18 11l-5.2 1.8L11 18l-1.8-5.2L4 11l5.2-1.8z') + p('m18.5 15.5.7 1.8 1.8.7-1.8.7-.7 1.8-.7-1.8-1.8-.7 1.8-.7z'),
    /* directional: add class n-icon--dir so they mirror in Arabic */
    'chevron-right': p('m9.5 6 6 6-6 6'),
    'chevron-down': p('m6 9.5 6 6 6-6'),
    'arrow-right': p('M4.5 12h15') + p('m13.5 6 6 6-6 6'),
    'arrow-up-right': p('M7 17 17 7') + p('M8.5 7H17v8.5'),
    logout: p('M10 4H6a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h4') + p('m15 8 4 4-4 4') + p('M19 12H9.5'),
    /* objects */
    bell: p('M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 2h-15z') + p('M10 20.5a2.2 2.2 0 0 0 4 0'),
    user: c(12, 8, 3.75) + p('M5 20a7 7 0 0 1 14 0'),
    users: c(9, 8.5, 3.25) + p('M3 19.5a6 6 0 0 1 12 0') + p('M15.5 5.6a3.25 3.25 0 0 1 0 5.8') + p('M17.5 14.2a6 6 0 0 1 3.5 5.3'),
    globe: c(12, 12, 8.5) + p('M3.5 12h17') + p('M12 3.5c2.5 2.6 3.8 5.4 3.8 8.5s-1.3 5.9-3.8 8.5c-2.5-2.6-3.8-5.4-3.8-8.5s1.3-5.9 3.8-8.5z'),
    sun: c(12, 12, 3.75) + p('M12 3v2') + p('M12 19v2') + p('M3 12h2') + p('M19 12h2') + p('m5.6 5.6 1.4 1.4') + p('m17 17 1.4 1.4') + p('m5.6 18.4 1.4-1.4') + p('m17 7 1.4-1.4'),
    moon: p('M20 14.5A8.5 8.5 0 1 1 9.5 4a7 7 0 0 0 10.5 10.5z'),
    tag: p('M3.5 12.3V5A1.5 1.5 0 0 1 5 3.5h7.3l8.2 8.2a1.5 1.5 0 0 1 0 2.1l-6.7 6.7a1.5 1.5 0 0 1-2.1 0z') + dot(8, 8),
    star: p('m12 3.5 2.6 5.4 5.9.8-4.3 4.1 1 5.9L12 16.9l-5.2 2.8 1-5.9-4.3-4.1 5.9-.8z'),
    pin: p('M9 4h6l-1 6 3 3.5H7l3-3.5z') + p('M12 13.5V21'),
    clock: c(12, 12, 8.5) + p('M12 7.5V12l3 2'),
    eye: p('M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z') + c(12, 12, 3),
    lock: '<rect x="5" y="10.5" width="14" height="10" rx="2.5"/>' + p('M8 10.5V8a4 4 0 0 1 8 0v2.5'),
    mic: '<rect x="9" y="3.5" width="6" height="11" rx="3"/>' + p('M5.5 11.5a6.5 6.5 0 0 0 13 0') + p('M12 18v3'),
    /* status */
    info: c(12, 12, 8.5) + p('M12 11v5.5') + dot(12, 7.8),
    success: c(12, 12, 8.5) + p('m8 12.2 2.8 2.8L16 9.5'),
    warning: p('M12 4 21 19.5H3z') + p('M12 10v4.5') + dot(12, 17),
    error: c(12, 12, 8.5) + p('m9 9 6 6') + p('m15 9-6 6'),
    help: c(12, 12, 8.5) + p('M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.7.3-1 .9-1 1.7') + dot(12, 16.8),
  };
  const DIRECTIONAL = ['chevron-right', 'arrow-right', 'arrow-up-right', 'logout', 'send'];
  DIRECTIONAL.pop(); // "send" points up; it does not mirror
  function svg(name) {
    return ICONS[name] ? `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name]}</svg>` : '';
  }
  /* Turns <i class="n-icon" data-icon="home"></i> into inline SVG. Safe to call again after adding DOM. */
  function render(scope) {
    (scope || document).querySelectorAll('.n-icon[data-icon]:not([data-ready])').forEach((el) => {
      const name = el.dataset.icon;
      el.innerHTML = svg(name);
      el.dataset.ready = '';
      if (DIRECTIONAL.includes(name)) el.classList.add('n-icon--dir');
    });
  }
  const api = { ICONS, DIRECTIONAL, svg, render, names: () => Object.keys(ICONS) };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.NasaqIcons = api;
})(typeof window !== 'undefined' ? window : globalThis);
