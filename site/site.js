// Velka, site test de la refonte v2. Animations :
// mots en fondu, lignes qui montent d'un masque, groupes en cascade, flèches aimantées avec un rebond,
// menu déroulant. Plus : vidéos jouées à l'écran, questions, choix du système. Sans bibliothèque.
(() => {
  const reduce = matchMedia('(prefers-reduced-motion: reduce)').matches;
  // Page française (fr/index.html, générée depuis la page anglaise) : textes construits ici, en français.
  const FR = document.documentElement.lang === 'fr';
  const t = (en, fr) => (FR ? fr : en);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  // Bouton FR / EN : le choix est gardé, le script du <head> le respecte ensuite.
  $$('[data-lang]').forEach((a) => a.addEventListener('click', () => {
    try { localStorage.setItem('velka-lang', a.dataset.lang); } catch (e) { /* stockage indisponible */ }
  }));

  // Découpe un texte en mots (<span class="w">), en gardant les espaces.
  const splitWords = (el) => {
    const words = el.textContent.trim().split(/\s+/);
    el.textContent = '';
    words.forEach((w, i) => {
      const s = document.createElement('span');
      s.className = 'w'; s.style.setProperty('--i', i); s.textContent = w;
      el.append(s, i < words.length - 1 ? ' ' : '');
    });
    return $$('.w', el);
  };

  // Découpe un texte en lignes réelles (selon la largeur) ; chaque ligne monte depuis un masque.
  const splitLines = (el) => {
    const text = el.dataset.text || (el.dataset.text = el.textContent.trim());
    if (!el.hasAttribute('aria-label') && /^H\d$/.test(el.tagName)) el.setAttribute('aria-label', text);
    el.textContent = text;
    const words = splitWords(el);
    const lines = [];
    words.forEach((w) => {
      const last = lines[lines.length - 1];
      if (last && Math.abs(last.top - w.offsetTop) < 4) last.words.push(w.textContent);
      else lines.push({ top: w.offsetTop, words: [w.textContent] });
    });
    el.textContent = '';
    lines.forEach((l, i) => {
      const ln = document.createElement('span'); ln.className = 'ln';
      const inner = document.createElement('span'); inner.style.setProperty('--i', i); inner.textContent = l.words.join(' ');
      ln.append(inner); el.append(ln, ' ');
    });
  };

  $$('[data-words]').forEach(splitWords);
  $$('[data-stagger]').forEach((g) => [...g.children].forEach((c, i) => c.style.setProperty('--i', i)));
  $$('.menu a').forEach((a, i) => a.style.setProperty('--i', i));
  const lineEls = $$('[data-lines]');

  // Entrées : déclenchées quand le haut de l'élément passe à 80 % de l'écran (70 % pour les cascades), une fois.
  const onEnter = (margin) => new IntersectionObserver((entries, obs) => {
    entries.forEach((e) => {
      if (!e.isIntersecting) return;
      e.target.classList.add('is-in'); obs.unobserve(e.target);
      $$('[data-count]', e.target).forEach(countUp);
      if (e.target.matches('[data-bounce]')) e.target.classList.add('bounce');
    });
  }, { rootMargin: `0px 0px -${margin}% 0px` });
  const io = onEnter(20);
  const ioStagger = onEnter(30);

  // Chiffres qui comptent jusqu'à leur valeur (mesures de légèreté).
  const countUp = (el) => {
    const to = parseFloat(el.dataset.count); const dec = +el.dataset.dec;
    if (reduce) return;
    const t0 = performance.now(); const dur = 1400;
    const step = (t) => {
      const p = Math.min(1, (t - t0) / dur);
      const v = (to * (1 - Math.pow(1 - p, 3))).toFixed(dec);
      el.textContent = FR ? v.replace('.', ',') : v;
      if (p < 1) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  };

  document.fonts.ready.then(() => {
    lineEls.forEach(splitLines);
    requestAnimationFrame(() => {
      document.body.classList.add('is-loaded');
      // après la découpe en lignes, sinon les textes déjà visibles n'animeraient pas
      $$('[data-reveal], [data-words], [data-lines], [data-bounce]').forEach((el) => io.observe(el));
      $$('[data-stagger]').forEach((el) => ioStagger.observe(el));
    });
  });
  let rt; let lastW = innerWidth;
  addEventListener('resize', () => {
    if (innerWidth === lastW) return; // la barre d'adresse des téléphones change seulement la hauteur
    lastW = innerWidth; clearTimeout(rt); rt = setTimeout(() => lineEls.forEach(splitLines), 150);
  });

  // Thème : le site suit le système ; le bouton passe en clair ou en sombre et le retient. Si le choix revient à celui
  // du système, il est oublié : le site suit de nouveau le système.
  const themeBtn = document.querySelector('[data-theme-btn]');
  const root = document.documentElement;
  const label = () => {
    const to = root.dataset.theme === 'dark' ? 'light' : 'dark';
    const txt = t(`Switch to ${to} theme`, to === 'dark' ? 'Passer en thème sombre' : 'Passer en thème clair');
    themeBtn.setAttribute('aria-label', txt);
    themeBtn.title = txt;
  };
  if (themeBtn && window.velkaTheme) {
    label();
    themeBtn.addEventListener('click', () => {
      const to = root.dataset.theme === 'dark' ? 'light' : 'dark';
      const sys = matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
      const swap = () => { window.velkaTheme.set(to === sys ? 'system' : to); label(); };
      // Fondu enchaîné de toute la page (View Transitions) ; sinon, ou avec « réduire les animations », changement direct.
      if (document.startViewTransition && !reduce) document.startViewTransition(swap); else swap();
    });
    matchMedia('(prefers-color-scheme: dark)').addEventListener('change', label);
  }

  // Barre du haut : un trait dès qu'on a défilé.
  const nav = document.querySelector('[data-nav]');
  const onScroll = () => nav.classList.toggle('is-scrolled', scrollY > 8);
  addEventListener('scroll', onScroll, { passive: true }); onScroll();

  // Flèches rondes aimantées : la flèche suit la souris dans le bouton (±20 % en largeur, ±30 % en hauteur).
  $$('.magnet').forEach((b) => {
    b.style.setProperty('--dir', b.dataset.bounce || 1);
    if (reduce) return;
    b.addEventListener('pointermove', (e) => {
      if (e.pointerType !== 'mouse') return;
      const r = b.getBoundingClientRect();
      const x = (e.clientX - r.left) / r.width - 0.5; const y = (e.clientY - r.top) / r.height - 0.5;
      b.style.setProperty('--mx', `${x * 40}%`); b.style.setProperty('--my', `${y * 60}%`);
    });
    b.addEventListener('pointerleave', () => { b.style.setProperty('--mx', '0'); b.style.setProperty('--my', '0'); });
  });

  // Menu déroulant « Inside Velka » : survol, clic ou clavier ; Échap et clic ailleurs le ferment.
  $$('[data-drop]').forEach((d) => {
    const btn = d.querySelector('button');
    let t;
    // Ouvert par le survol : le clic qui suit (souris déjà dessus) le garde ouvert au lieu de le refermer.
    let byHover = false;
    const set = (open) => { d.classList.toggle('is-open', open); btn.setAttribute('aria-expanded', String(open)); };
    btn.addEventListener('click', () => { set(byHover || !d.classList.contains('is-open')); byHover = false; });
    d.addEventListener('pointerenter', (e) => { if (e.pointerType === 'mouse') { clearTimeout(t); if (!d.classList.contains('is-open')) byHover = true; set(true); } });
    d.addEventListener('pointerleave', (e) => { if (e.pointerType === 'mouse') { byHover = false; t = setTimeout(() => set(false), 150); } });
    d.addEventListener('focusout', (e) => { if (!d.contains(e.relatedTarget)) set(false); });
    d.addEventListener('click', (e) => { if (e.target.closest('a')) set(false); });
    addEventListener('keydown', (e) => { if (e.key === 'Escape' && d.classList.contains('is-open')) { set(false); btn.focus(); } });
  });

  // Vidéos : jouées seulement quand elles sont à l'écran.
  const vio = new IntersectionObserver((entries) => {
    entries.forEach((e) => {
      const v = e.target;
      if (e.isIntersecting) { v.preload = 'auto'; if (!reduce) v.play().catch(() => {}); } else v.pause();
    });
  }, { rootMargin: '200px 0px' });
  $$('video[data-autoplay]').forEach((v) => vio.observe(v));

  // Menu des petits écrans : se ferme sur un lien, sur Échap, ou si l'écran s'élargit.
  const menu = document.querySelector('[data-menu]');
  const menuBtn = document.querySelector('[data-menu-btn]');
  const setMenu = (open) => { menu.hidden = !open; menuBtn.setAttribute('aria-expanded', String(open)); };
  menuBtn.addEventListener('click', () => setMenu(menu.hidden));
  menu.addEventListener('click', (e) => { if (e.target.closest('a')) setMenu(false); });
  addEventListener('keydown', (e) => { if (e.key === 'Escape' && !menu.hidden) { setMenu(false); menuBtn.focus(); } });
  matchMedia('(min-width: 992px)').addEventListener('change', (e) => { if (e.matches) setMenu(false); });

  // Questions : une réponse ouverte à la fois. Une réponse fermée est inerte : ses liens ne prennent pas le focus.
  const faqSet = (item, open) => {
    item.classList.toggle('is-open', open);
    item.querySelector('button').setAttribute('aria-expanded', String(open));
    item.querySelector('.faq__a').inert = !open;
  };
  $$('[data-faq] .faq__item').forEach((item) => {
    faqSet(item, false);
    item.querySelector('button').addEventListener('click', () => {
      const open = !item.classList.contains('is-open');
      $$('[data-faq] .faq__item.is-open').forEach((o) => faqSet(o, false));
      faqSet(item, open);
    });
  });
  // Liens vers une question (#q3) : la réponse s'ouvre et la question s'arrête sous la barre. Défilement fait ici,
  // car l'entrée en cascade décale encore la question pendant le défilement natif (offsetTop ignore ce décalage).
  $$('a[href^="#q"]').forEach((a) => a.addEventListener('click', (e) => {
    const b = document.getElementById(a.hash.slice(1));
    if (!b) return;
    e.preventDefault();
    // Réponse ouverte au-dessus : elle se replie pendant le défilement, la question remonte d'autant.
    let y = b.getAttribute('aria-expanded') === 'true' ? 0 : -$$('[data-faq] .faq__item.is-open .faq__a')
      .filter((x) => x.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING).reduce((s, x) => s + x.offsetHeight, 0);
    if (b.getAttribute('aria-expanded') === 'false') b.click();
    for (let el = b; el; el = el.offsetParent) y += el.offsetTop;
    scrollTo({ top: y - parseFloat(getComputedStyle(root).scrollPaddingTop), behavior: reduce ? 'auto' : 'smooth' });
    history.pushState(null, '', a.hash);
    b.focus({ preventScroll: true });
  }));

  // Film de présentation en grand.
  const dlg = document.querySelector('[data-reel]');
  const big = dlg.querySelector('video');
  document.querySelector('[data-reel-open]').addEventListener('click', () => { dlg.showModal(); big.currentTime = 0; big.play().catch(() => {}); });
  dlg.querySelector('[data-reel-close]').addEventListener('click', () => dlg.close());
  dlg.addEventListener('click', (e) => { if (e.target === dlg) dlg.close(); });
  dlg.addEventListener('close', () => big.pause());

  // Téléchargement : fichier selon le système choisi (deviné au chargement).
  const REL = 'https://github.com/Keeyzn/velka-app/releases/latest/download/';
  const OS = {
    windows: { name: 'Windows', req: t('Windows 10 or 11, 64-bit', 'Windows 10 ou 11, 64 bits'), file: 'velka-setup.exe', alt: '<a class="link" href="' + REL + 'velka.exe">' + t('Portable version', 'Version portable') + '</a>' },
    mac: { name: 'macOS', req: t('macOS 11 or later, Apple Silicon', 'macOS 11 ou plus récent, Apple Silicon'), file: 'Velka-mac.dmg', alt: t('The first time, try to open Velka, then click Open Anyway in System Settings, Privacy &amp; Security', 'La première fois, essayez d’ouvrir Velka, puis cliquez sur « Ouvrir quand même » dans Réglages Système, Confidentialité et sécurité') },
    linux: { name: 'Linux', req: t('x86_64, X11 or Wayland', 'x86_64, X11 ou Wayland'), file: 'Velka-x86_64.AppImage', alt: t('Then allow it to run as a program: right-click it, then Properties, then Permissions (the menu names vary). Or type <code>chmod +x Velka-x86_64.AppImage</code> in a terminal.', 'Ensuite, autorisez-le à s’exécuter comme un programme : clic droit, Propriétés, puis Permissions (les noms des menus varient). Ou tapez <code>chmod +x Velka-x86_64.AppImage</code> dans un terminal.') },
  };
  const form = document.querySelector('[data-dl]');
  const set = (key) => {
    const o = OS[key];
    form.querySelector('[data-dl-os]').textContent = o.name;
    form.querySelector('[data-dl-req]').textContent = o.req;
    form.querySelector('[data-dl-file]').textContent = o.file;
    form.querySelector('[data-dl-alt]').innerHTML = o.alt;
    form.querySelector('[data-dl-btn]').href = REL + o.file;
  };
  form.addEventListener('change', (e) => set(e.target.value));
  const ua = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || navigator.userAgent;
  const guess = /mac/i.test(ua) ? 'mac' : /linux|x11/i.test(ua) && !/android/i.test(ua) ? 'linux' : 'windows';
  form.querySelector(`input[value="${guess}"]`).checked = true;
  set(guess);
  // Téléphone ou tablette (iPad compris, qui se présente comme un Mac tactile) : l'appli ne s'y installe pas.
  const plat = (navigator.userAgentData && navigator.userAgentData.platform) || '';
  const handheld = /android|ios/i.test(plat) || /android|iphone|ipad|ipod/i.test(navigator.userAgent) || (/mac/i.test(navigator.platform) && navigator.maxTouchPoints > 1);
  const note = form.querySelector('[data-dl-mobile]');
  if (note) note.hidden = !handheld;
})();
