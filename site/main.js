// Site de Velka : langue (anglais par défaut, français si le navigateur est en français) et bouton de
// téléchargement adapté au système. Aucun traceur, aucun cookie : la langue choisie est seulement gardée dans le
// navigateur (localStorage). Script classique, exécuté avant les modules du kit (motion.js découpe le titre en
// mots pour son entrée : il doit trouver le texte dans la bonne langue).
(function () {
  "use strict";

  var FR = {
    "skip": "Aller au contenu",
    "nav.features": "Fonctionnalités",
    "nav.download": "Télécharger",
    "nav.security": "Sécurité",
    "nav.faq": "Questions",
    "nav.donate": "Faire un don",
    "cta.main": "Télécharger Velka",
    "menu.watch": "Regarder",
    "menu.player": "Lecteur et chat",
    "menu.player.d": "Les deux dans une fenêtre",
    "menu.multi": "Multistream",
    "menu.multi.d": "Jusqu'à quatre lives à la fois",
    "menu.mini": "Mini-lecteur",
    "menu.mini.d": "Reste au premier plan",
    "menu.follow": "Suivre",
    "menu.alerts": "Alertes de live",
    "menu.alerts.d": "Quand un favori démarre",
    "menu.open": "Code ouvert",
    "menu.open.d": "GPL-3.0, développé en public",
    "menu.card.t": "Velka 2.0",
    "menu.card.d": "Logiciel libre, pour tout le monde",
    "hero.title": "Un lecteur Twitch léger pour votre ordinateur",
    "hero.lead": "La vidéo et le chat dans une seule fenêtre, jusqu'à quatre lives à la fois, un mini-lecteur et une alerte quand un favori passe en direct. Gratuit sur Windows, macOS et Linux.",
    "hero.github": "Voir le code sur GitHub",
    "hero.proof": "Fonctionne sans compte Twitch. Non affilié à Twitch.",
    "player.title": "Velka ouvre le live à côté de son chat",
    "player.sub": "Choisissez une chaîne parmi celles que vous suivez : elle s'ouvre à côté de son chat, avec les émotes Twitch, 7TV, BTTV et FFZ. Le chat passe à gauche ou à droite, ou se replie en un clic.",
    "features.title": "Ce que Velka fait pour vous.",
    "features.grey": "Rien qui ralentit.",
    "f1.t": "Ouvre vos favoris en direct",
    "f1.d": "La barre latérale liste vos favoris en direct, avec leur jeu et le nombre de spectateurs. Un clic, et le live démarre.",
    "f3.t": "Lit quatre lives à la fois",
    "f3.d": "Le multistream affiche jusqu'à quatre chaînes sur un écran. Vous entendez celle que vous choisissez, et changez d'un clic.",
    "trust.title": "Le code de Velka est ouvert, ses fichiers vérifiés",
    "trust.sub": "Le code source est public, sous licence GPL-3.0. Chaque version est compilée par GitHub Actions à partir de ce code, puis signée.",
    "t1": "Aucune télémétrie, aucune statistique d'usage, aucune publicité ajoutée.",
    "t2": "La connexion Twitch est facultative et passe par la page officielle de Twitch ; les jetons restent chiffrés sur votre ordinateur.",
    "t3": "Les mises à jour sont vérifiées par une signature Ed25519 avant d'être installées.",
    "t4": "Des empreintes SHA-256 accompagnent chaque version dans SHA256SUMS.txt.",
    "t4.link": "Vérifier un fichier téléchargé",
    "install.title": "Téléchargez Velka pour votre ordinateur.",
    "install.grey": "Gratuit, sur les trois systèmes.",
    "install.sub": "Au premier lancement, « Tout installer » récupère Streamlink et libmpv depuis leurs sources officielles.",
    "win.req": "Windows 10 ou 11, 64 bits",
    "win.btn": "Obtenir l'installateur",
    "win.portable": "Version portable",
    "win.note": "Si Windows affiche « Windows a protégé votre ordinateur », cliquez sur Informations complémentaires, puis Exécuter quand même.",
    "mac.req": "macOS 11 ou plus récent, Apple Silicon",
    "mac.btn": "Obtenir l'image disque",
    "mac.note": "Glissez Velka dans Applications. La première fois : clic droit sur Velka, puis Ouvrir.",
    "linux.req": "x86_64, X11 ou Wayland",
    "linux.btn": "Obtenir l'AppImage",
    "linux.note": "Rendez-le exécutable, puis ouvrez-le :",
    "faq.title": "Questions",
    "faq.sub": "Autre chose ? Ouvrez un ticket sur GitHub.",
    "faq.link": "Poser une question sur GitHub",
    "q1": "Velka est-il vraiment gratuit ?",
    "a1": "Oui, et il le restera : c'est un logiciel libre. Vous pouvez soutenir le projet par un don, sans contrepartie.",
    "a1.link": "Faire un don sur Ko-fi",
    "q2": "Pourquoi Windows ou macOS affichent-ils un avertissement ?",
    "a2": "Les fichiers ne sont pas signés par un certificat payant. Sur Windows, cliquez sur Informations complémentaires, puis Exécuter quand même ; sur macOS, clic droit sur Velka, puis Ouvrir. Vous pouvez d'abord vérifier chaque fichier avec SHA256SUMS.txt.",
    "q3": "Faut-il un compte Twitch ?",
    "a3": "Non. La connexion sert seulement à écrire dans le chat et à retrouver les chaînes que vous suivez.",
    "q4": "Velka est-il fait par Twitch ?",
    "a4": "Non. Velka est un projet indépendant. « Twitch » est une marque de Twitch Interactive, Inc.",
    "q5": "Comment désinstaller Velka ?",
    "a5": "Ouvrez Réglages, puis Avancé et Système, puis « Désinstaller » : l'application et ses données sont supprimées.",
    "close.title": "Regardez Twitch en dehors du navigateur",
    "close.sub": "Gratuit, sans compte, pour Windows, macOS et Linux.",
    "foot.lede": "Un lecteur Twitch léger, libre et gratuit.",
    "foot.app": "Application",
    "foot.project": "Projet",
    "foot.follow": "Suivre",
    "foot.support": "Soutenir",
    "foot.releases": "Versions",
    "foot.license": "Logiciel libre sous licence GPL-3.0-or-later.",
    "foot.aff": "Non affilié à Twitch.",
    "alt.home": "Accueil de Velka : favoris en direct avec leurs aperçus et le nombre de spectateurs",
    "alt.multi": "Multistream de Velka : quatre lives en même temps",
    "f2.t": "Lit dans la qualité choisie",
    "f2.d": "Source, 1080p, 720p, 480p ou audio seul, faible latence et décodage par la carte graphique. Les changements s'appliquent tout de suite.",
    "f4.t": "S'accorde à votre bureau",
    "f4.d": "Thème Système, Clair, Slate ou Dark, six couleurs d'accent, raccourcis clavier et 25 langues.",
    "alt.hero": "Accueil de Velka : les favoris en direct avec leur nombre de spectateurs, et une alerte qui signale que sodapoppin vient de démarrer",
    "alt.app": "Lecteur de Velka : le live avec ses contrôles et le choix de qualité, ses informations dessous et le chat à côté",
    "alt.playback": "Réglages de Velka, Lecture : qualité par défaut, faible latence et décodage vidéo",
    "alt.appearance": "Réglages de Velka, Apparence : thème et couleur d'accent",
    "alt.slate": "Accueil de Velka dans le thème Slate",
    "alt.install": "Premier lancement de Velka : Streamlink et libmpv à installer, et le bouton Tout installer",
    "film.title": "Velka en cinquante secondes",
    "film.sub": "L'accueil, le lecteur, le multistream et le mini-lecteur, filmés dans l'application.",
    "alt.film": "Film de présentation de Velka",
    "alt.favs": "Liste des favoris de Velka : chaque chaîne avec son jeu et son nombre de spectateurs",
    "meta.title": "Velka : lecteur Twitch léger pour Windows, macOS et Linux",
    "meta.desc": "Regardez Twitch dans une vraie application : vidéo et chat dans une seule fenêtre, jusqu'à quatre lives à la fois, un mini-lecteur et des alertes. Libre et gratuit."
  };

  var nodes = document.querySelectorAll("[data-i18n]");
  var htmls = document.querySelectorAll("[data-i18n-html]");
  var alts = document.querySelectorAll("[data-i18n-alt]");
  var labels = document.querySelectorAll("[data-i18n-label]");
  var meta = document.querySelector('meta[name="description"]');

  // Textes anglais : ceux de la page, lus une fois au chargement.
  var EN = { "meta.title": document.title, "meta.desc": meta ? meta.getAttribute("content") : "" };
  var i;
  for (i = 0; i < nodes.length; i++) EN[nodes[i].getAttribute("data-i18n")] = nodes[i].textContent;
  for (i = 0; i < htmls.length; i++) EN[htmls[i].getAttribute("data-i18n-html")] = htmls[i].innerHTML;
  for (i = 0; i < alts.length; i++) EN[alts[i].getAttribute("data-i18n-alt")] = alts[i].getAttribute("alt");
  for (i = 0; i < labels.length; i++) EN[labels[i].getAttribute("data-i18n-label")] = labels[i].getAttribute("aria-label");

  var button = document.getElementById("lang");
  var current = "en";

  function apply(lang) {
    var table = lang === "fr" ? FR : EN;
    var k, j;
    for (j = 0; j < nodes.length; j++) { k = nodes[j].getAttribute("data-i18n"); if (table[k] !== undefined) nodes[j].textContent = table[k]; }
    // Textes avec un mot en gras : contenu fixe écrit dans ce fichier, jamais une donnée venue de l'extérieur.
    for (j = 0; j < htmls.length; j++) { k = htmls[j].getAttribute("data-i18n-html"); if (table[k] !== undefined) htmls[j].innerHTML = table[k]; }
    for (j = 0; j < alts.length; j++) { k = alts[j].getAttribute("data-i18n-alt"); if (table[k] !== undefined) alts[j].setAttribute("alt", table[k]); }
    for (j = 0; j < labels.length; j++) { k = labels[j].getAttribute("data-i18n-label"); if (table[k] !== undefined) labels[j].setAttribute("aria-label", table[k]); }
    document.title = table["meta.title"];
    if (meta) meta.setAttribute("content", table["meta.desc"]);
    document.documentElement.lang = lang;
    current = lang;
    button.textContent = lang === "fr" ? "EN" : "FR";
    button.setAttribute("aria-label", lang === "fr" ? "English" : "Français");
  }

  // Système détecté : le bouton du héros télécharge directement son fichier, et la carte de ce système porte le
  // bouton plein (les deux autres restent secondaires).
  function detectOs() {
    var ua = navigator.userAgent || "";
    if (/Windows/i.test(ua)) return "windows";
    if (/Mac OS X|Macintosh/i.test(ua) && !/iPhone|iPad/i.test(ua)) return "mac";
    if (/Linux/i.test(ua) && !/Android/i.test(ua)) return "linux";
    return null;
  }
  var files = { windows: "velka-setup.exe", mac: "Velka-mac.dmg", linux: "Velka-x86_64.AppImage" };
  var os = detectOs();
  if (os) {
    document.getElementById("dl-main").href = "https://github.com/Keeyzn/velka-app/releases/latest/download/" + files[os];
    var mine = document.querySelector('.os[data-os="' + os + '"] .btn');
    if (mine) { mine.classList.remove("btn--secondary"); mine.classList.add("btn--primary"); }
  }

  var film = document.getElementById("film-video");

  // Film : il démarre seul quand il arrive à l'écran et se met en pause quand il en sort. Son très bas (8 %).
  // Les navigateurs refusent la lecture automatique avec le son tant que le visiteur n'a pas encore cliqué ou
  // appuyé sur une touche dans la page : dans ce cas le film démarre muet, et le son (toujours à 8 %) arrive au
  // premier geste du visiteur. Rien ne bouge avec « Réduire les animations » : le film attend alors un clic.
  var FILM_VOLUME = 0.08;
  var reduce = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (film && "IntersectionObserver" in window && !reduce) {
    film.preload = "metadata";
    film.volume = FILM_VOLUME;
    var touchedByUser = false;   // le visiteur a lui-même mis en pause ou réglé le son : on ne force plus rien
    var playing = false;

    var unmuteOnGesture = function () {
      film.muted = false;
      film.volume = FILM_VOLUME;
      ["pointerdown", "keydown", "touchstart"].forEach(function (t) { document.removeEventListener(t, unmuteOnGesture, true); });
    };

    var start = function () {
      film.muted = false;
      film.volume = FILM_VOLUME;
      var p = film.play();
      if (p && p.catch) {
        p.catch(function () {
          // Son refusé par le navigateur : lecture muette, le son viendra au premier geste.
          film.muted = true;
          film.play().catch(function () { /* lecture refusée : le bouton de lecture reste là */ });
          ["pointerdown", "keydown", "touchstart"].forEach(function (t) { document.addEventListener(t, unmuteOnGesture, true); });
        });
      }
    };

    film.addEventListener("pause", function () { if (playing && document.visibilityState === "visible" && !film.dataset.autoPause) touchedByUser = true; });
    film.addEventListener("volumechange", function () { if (!film.muted && film.volume !== FILM_VOLUME) touchedByUser = true; });

    new IntersectionObserver(function (entries) {
      entries.forEach(function (e) {
        if (e.isIntersecting && e.intersectionRatio >= 0.5) {
          if (!touchedByUser && film.paused) { playing = true; start(); }
        } else if (!film.paused) {
          film.dataset.autoPause = "1";
          film.pause();
          delete film.dataset.autoPause;
        }
      });
    }, { threshold: [0, 0.5] }).observe(film);
  }

  // Français si la langue principale du navigateur est le français ; sinon anglais. Un choix fait avec le bouton
  // est gardé.
  function browserIsFrench() {
    var first = (navigator.languages && navigator.languages[0]) || navigator.language || "";
    return first.toLowerCase().indexOf("fr") === 0;
  }
  var saved = null;
  try { saved = localStorage.getItem("velka-lang"); } catch (e) { /* stockage indisponible */ }
  apply(saved === "fr" || saved === "en" ? saved : (browserIsFrench() ? "fr" : "en"));

  button.addEventListener("click", function () {
    var next = current === "fr" ? "en" : "fr";
    apply(next);
    try { localStorage.setItem("velka-lang", next); } catch (e) { /* stockage indisponible */ }
  });
})();
