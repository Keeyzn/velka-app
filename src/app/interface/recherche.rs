//! Recherche au milieu de l'écran : la page s'assombrit, on tape, et les chaînes arrivent en cartes. Le menu ou Ctrl K l'ouvre ; Échap
//! ou un clic à côté la ferme. Elle ouvre un live, ou l'ajoute au multistream.
use super::barre::Demande;
use super::composants as c;
use super::icones::{self, Icone};
use super::style::{self, Texte};
use crate::app::logique::accueil::LiveInfo;
use crate::app::*;
use crate::i18n::tr;
use crate::proximite::{proximite, Proximite};
use crate::twitch::Categorie;
use eframe::egui::{pos2, vec2, Pos2, Rect, Sense, Ui, Vec2};

const LARGEUR: f32 = 780.0;
/// Champ : plus grand que les autres, c'est la seule chose à faire ici.
const CHAMP: f32 = style::H_LIGNE_HAUTE;
/// Haut du panneau, en part de la fenêtre : un peu au-dessus du milieu, il a la place de grandir vers le bas.
const HAUT: f32 = 0.13;
/// À l'ouverture : la taille de départ, et le chemin parcouru vers le bas.
pub(super) const DEPART: f32 = 0.96;
pub(super) const GLISSE: f32 = 10.0;
/// Lives montrés avant d'avoir tapé, et chaînes récentes dessous.
const LIVES: usize = 6;
const RECENTS: usize = 4;
const H_PROPOSITION: f32 = 40.0;
/// Catégories proposées, et leur jaquette dans une ligne.
const JEUX: usize = 4;
const JAQUETTE: Vec2 = vec2(24.0, 32.0);
/// Entrée avant les résultats : ils sont attendus ce temps au plus (secondes), pour ouvrir la bonne chaîne.
const ATTENTE: f64 = 2.0;
/// Une chaîne hors ligne passe devant un live inconnu au nom aussi proche si elle a au moins ce nombre de fois ses abonnés.
const BIEN_PLUS_SUIVIE: u64 = 50;
/// Nom tapé proposé tel quel à partir de cette longueur.
const NOM_MIN: usize = 3;

/// Ce qui passe d'une image à l'autre.
#[derive(Clone, Default)]
struct Etat {
    ouverte: bool,
    /// Ajouter au multistream, au lieu d'ouvrir le live.
    ajouter: bool,
    /// Page où elle s'est ouverte : si la page change, elle se ferme.
    page: Option<View>,
    /// Vient de s'ouvrir : le champ prend le clavier dès qu'il est dessiné.
    main: bool,
    /// Texte à effacer une fois refermée.
    a_effacer: bool,
    /// Rang choisi : les cartes, puis les lignes.
    choix: usize,
    /// Choisi par l'utilisateur ; sinon, c'est ce qui correspond le mieux au texte.
    deplace: bool,
    /// Entrée a été pressée, à cette heure.
    valide: Option<f64>,
    /// Hauteur des résultats à la dernière image.
    contenu: f32,
    /// Pour `ajouter` : les lives déjà là, qui ne sont pas proposés. Plus relevés pendant la fermeture : celui qu'on vient d'ajouter
    /// disparaissait des résultats.
    deja: Vec<String>,
}

fn id() -> egui::Id {
    egui::Id::unique("recherche_centrale")
}

fn etat(ctx: &egui::Context) -> Etat {
    ctx.data(|d| d.get_temp(id())).unwrap_or_default()
}

fn retenir(ctx: &egui::Context, e: Etat) {
    ctx.data_mut(|d| d.insert_temp(id(), e));
}

pub(super) fn ouverte(ctx: &egui::Context) -> bool {
    etat(ctx).ouverte
}

pub(super) fn ouvrir(ctx: &egui::Context, ajouter: bool) {
    let e = Etat {
        ouverte: true,
        ajouter,
        page: None,
        main: true,
        choix: 0,
        deplace: false,
        valide: None,
        ..etat(ctx)
    };
    retenir(ctx, e);
}

/// Déplacement demandé au clavier.
#[derive(Default)]
struct Touches {
    pas: i32,
    rangee: i32,
    valider: bool,
    fermer: bool,
}

impl Touches {
    fn lire(ctx: &egui::Context) -> Self {
        use egui::{Key, Modifiers};
        ctx.input_mut(|i| {
            let mut appui = |m, k| i.consume_key(m, k);
            let non = Modifiers::NONE;
            let recule = appui(Modifiers::SHIFT, Key::Tab);
            Self {
                pas: i32::from(appui(non, Key::Tab)) - i32::from(recule),
                rangee: i32::from(appui(non, Key::ArrowDown)) - i32::from(appui(non, Key::ArrowUp)),
                valider: appui(non, Key::Enter),
                fermer: appui(non, Key::Escape),
            }
        })
    }
}

/// Rang suivant : d'un en un avec Tab ; de rangée en rangée avec les flèches (`par_ligne` cartes, puis une ligne à la fois).
fn deplacer(choix: usize, t: &Touches, cartes: usize, total: usize, par_ligne: usize) -> usize {
    if total == 0 {
        return 0;
    }
    let choix = choix.min(total - 1);
    if t.pas != 0 {
        return (choix as i32 + t.pas).rem_euclid(total as i32) as usize;
    }
    match t.rangee {
        1 if choix < cartes => (choix + par_ligne)
            .min(if choix / par_ligne == (cartes - 1) / par_ligne {
                cartes
            } else {
                cartes - 1
            })
            .min(total - 1),
        1 => (choix + 1).min(total - 1),
        -1 if choix < cartes => choix.checked_sub(par_ligne).unwrap_or(choix),
        -1 => choix.saturating_sub(1),
        _ => choix,
    }
}

/// `deplacer`, avec une ligne seule au-dessus des cartes si `tete`.
fn deplacer_sous(
    tete: bool,
    choix: usize,
    t: &Touches,
    cartes: usize,
    total: usize,
    par_ligne: usize,
) -> usize {
    if !tete || t.pas != 0 || total == 0 {
        return deplacer(choix, t, cartes, total, par_ligne);
    }
    match (choix, t.rangee) {
        (0, 1) => 1.min(total - 1),
        (0, _) => 0,
        // Première rangée : au-dessus, il y a la ligne.
        (c, -1) if c <= par_ligne.min(cartes).max(1) => 0,
        (c, _) => 1 + deplacer(c - 1, t, cartes, total - 1, par_ligne),
    }
}

/// Ce que la recherche propose, dans l'ordre affiché.
#[derive(Default)]
struct Trouvees {
    /// Ce qu'« Entrée » ouvre, quand ce n'est pas le premier live : en premier, pour qu'on le voie sans défiler.
    tete: Option<Choisi>,
    /// En cartes.
    lives: Vec<LiveInfo>,
    /// Les lives sont les plus regardés du moment : rien n'est tapé, et on ne suit personne.
    populaires: bool,
    jeux: Vec<Categorie>,
    /// Hors ligne, ou pas encore connues.
    chaines: Vec<String>,
}

/// Ce que l'appli sait des chaînes, pour choisir ce qu'« Entrée » ouvre.
struct Connues<'a> {
    /// La chaîne du nom exact : favori, suivie, récente ou en direct.
    familiere: bool,
    /// Elle existe, et aucune autre n'est plus probable.
    existe: bool,
    /// Twitch la propose de lui-même.
    proposee: bool,
    favoris: &'a [String],
    /// Favori, suivie ou récente.
    sienne: &'a dyn Fn(&str) -> bool,
    abonnes: &'a dyn Fn(&str) -> Option<u64>,
}

impl Trouvees {
    fn total(&self) -> usize {
        usize::from(self.tete.is_some()) + self.lives.len() + self.jeux.len() + self.chaines.len()
    }

    /// Ce qu'il y a à ce rang.
    fn au_rang(&self, i: usize) -> Option<Choisi> {
        let Some(i) = i.checked_sub(usize::from(self.tete.is_some())) else {
            return self.tete.clone();
        };
        let (l, j) = (self.lives.len(), self.jeux.len());
        if i < l {
            Some(Choisi::Chaine(self.lives[i].login.clone()))
        } else if i < l + j {
            Some(Choisi::Jeu(self.jeux[i - l].clone()))
        } else {
            self.chaines.get(i - l - j).cloned().map(Choisi::Chaine)
        }
    }

    /// Le résultat de ce rang passe devant les autres.
    fn mettre_en_tete(&mut self, rang: usize) {
        let (l, j) = (self.lives.len(), self.jeux.len());
        if rang < l {
            self.lives[..=rang].rotate_right(1);
        } else if rang < l + j {
            let jeu = self.jeux.remove(rang - l);
            if l == 0 {
                self.jeux.insert(0, jeu);
            } else {
                self.tete = Some(Choisi::Jeu(jeu));
            }
        } else if rang < l + j + self.chaines.len() {
            let chaine = self.chaines.remove(rang - l - j);
            if l + j == 0 {
                self.chaines.insert(0, chaine);
            } else {
                self.tete = Some(Choisi::Chaine(chaine));
            }
        }
    }

    /// Rang d'une chaîne.
    fn rang(&self, est: impl Fn(&str) -> bool) -> Option<usize> {
        let avant = self.lives.len() + self.jeux.len();
        let live = self.lives.iter().position(|v| est(&v.login));
        live.or_else(|| {
            let i = self.chaines.iter().position(|l| est(l))?;
            Some(avant + i)
        })
    }

    /// À part la chaîne qui a exactement ce nom, une autre est sans doute celle qu'on cherche : le texte est le début de son nom, ou
    /// toutes celles trouvées y ressemblent à une faute près.
    fn une_autre_est_probable(&self, texte: &str) -> bool {
        let lives = self.lives.iter().map(|v| v.login.as_str());
        let mieux = lives
            .chain(self.chaines.iter().map(String::as_str))
            .map(|l| proximite(texte, l))
            .filter(|p| *p != Proximite::Exact)
            .min();
        matches!(
            mieux,
            Some(Proximite::Pareil | Proximite::Debut | Proximite::Proche)
        )
    }

    /// La chaîne qui a exactement ce nom, hors ligne : devant les autres chaînes, juste après ce qu'« Entrée » ouvre.
    fn rapprocher_l_exacte(&mut self, nom: &str) {
        if let Some(i) = self.chaines.iter().position(|l| l == nom) {
            self.chaines[..=i].rotate_right(1);
        }
    }

    /// Le nom le plus proche du texte, à part le nom exact ; à égalité, un live, sauf devant une chaîne hors ligne bien plus suivie
    /// (une petite chaîne qui commence pareil passait devant celle que tout le monde cherche).
    fn le_plus_proche(&self, texte: &str, c: &Connues) -> Option<(&str, Proximite)> {
        let proche = |l: &&str| proximite(texte, l);
        let lives = self.lives.iter().map(|v| v.login.as_str());
        let autres = self.chaines.iter().map(String::as_str);
        let live = lives.filter(|l| *l != texte).min_by_key(proche);
        let autre = autres.filter(|l| *l != texte).min_by_key(proche);
        let (Some(l), Some(a)) = (live, autre) else {
            return live.or(autre).map(|n| (n, proximite(texte, n)));
        };
        let (pl, pa) = (proximite(texte, l), proximite(texte, a));
        let bien_plus_suivie = || match ((c.abonnes)(l), (c.abonnes)(a)) {
            (Some(l), Some(a)) => a >= l.max(1).saturating_mul(BIEN_PLUS_SUIVIE),
            _ => false,
        };
        let egales = pa == pl && pa != Proximite::Autre;
        if pa < pl || (egales && !(c.sienne)(l) && bien_plus_suivie()) {
            Some((a, pa))
        } else {
            Some((l, pl))
        }
    }

    /// Ce que « Entrée » ouvre si on n'a rien choisi. Le nom exact d'une chaîne passe devant tout si on la connaît (`familiere`) ;
    /// puis la catégorie de ce nom, un favori qui commence ainsi, une catégorie qui commence ainsi si aucune chaîne ne le fait
    /// vraiment, la chaîne exacte même inconnue (`existe`), et le nom le plus proche.
    fn par_defaut(&self, texte: &str, c: &Connues) -> usize {
        let texte = texte.trim().trim_start_matches(['@', '#']).to_lowercase();
        let exacte = self.rang(|l| l == texte);
        let jeu = |est: &dyn Fn(&str) -> bool| {
            let i = self
                .jeux
                .iter()
                .position(|j| est(&j.affiche.to_lowercase()))?;
            Some(self.lives.len() + i)
        };
        // Le nom exact d'une chaîne que Twitch propose, plus suivie que le favori : c'est elle qu'on a écrite.
        let moins_que_l_exacte = |f: &str| {
            let (Some(e), Some(f)) = ((c.abonnes)(&texte), (c.abonnes)(f)) else {
                return false;
            };
            c.proposee && e > f
        };
        let favori = || {
            self.rang(|l| {
                c.favoris.iter().any(|f| f == l)
                    && proximite(&texte, l) <= Proximite::Debut
                    && !moins_que_l_exacte(l)
            })
        };
        let mieux = self.le_plus_proche(&texte, c);
        // « just chat », « league » : la catégorie qui commence ainsi, sauf si une chaîne a ce nom en entier, ou commence aussi par ce
        // mot. Hors ligne et inconnue, cette chaîne ne compte pas si le mot de la catégorie est entier.
        let debut_de_jeu = || {
            let mot_entier = |n: &str| {
                n.strip_prefix(&texte)
                    .is_some_and(|r| !r.starts_with(char::is_alphanumeric))
            };
            let commence = || jeu(&|n| n.starts_with(&texte));
            match mieux {
                Some((_, p)) if p <= Proximite::Pareil => None,
                _ if texte.contains(' ') => commence(),
                _ if c.proposee => None,
                Some((l, Proximite::Debut)) => {
                    let compte = (c.sienne)(l) || self.lives.iter().any(|v| v.login == l);
                    jeu(&mot_entier).filter(|_| !compte)
                }
                _ => commence(),
            }
        };
        exacte
            .filter(|_| c.familiere)
            .or_else(|| jeu(&|n| n == texte))
            .or_else(|| texte.contains(' ').then(debut_de_jeu).flatten())
            .or_else(favori)
            .or_else(debut_de_jeu)
            .or(exacte.filter(|_| c.existe))
            .or_else(|| mieux.and_then(|(m, _)| self.rang(|l| l == m)))
            .unwrap_or(0)
    }
}

/// Ce que « Entrée » ou un clic a choisi.
#[derive(Clone, Debug, PartialEq)]
enum Choisi {
    Chaine(String),
    Jeu(Categorie),
}

impl VelkaApp {
    pub(super) fn recherche_centrale(&mut self, ctx: &egui::Context) {
        let mut e = etat(ctx);
        if e.ouverte && *e.page.get_or_insert(self.view) != self.view {
            self.fermer_la_recherche(ctx, &mut e);
        }
        // Sous les Réglages, c'est leur champ qu'elle désigne.
        let ici = self.view != View::Settings;
        if ici && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K)) {
            if e.ouverte {
                self.fermer_la_recherche(ctx, &mut e);
            } else if self.lives_du_multi_affiches() && self.multi.len() >= multi::MULTI_MAX {
                self.dire(tr(multi::COMPLET));
            } else {
                ouvrir(
                    ctx,
                    self.lives_du_multi_affiches() && !self.multi.is_empty(),
                );
                e = etat(ctx);
            }
        }
        if !self.choix_des_lives() {
            self.multi_a_creer = usize::from(e.ouverte && e.ajouter);
        }
        let k = style::ouvre(ctx, id().with("ouverture"), e.ouverte);
        if k <= 0.0 && !e.ouverte {
            // Refermée : le texte ne sert plus. Effacé plus tôt, les résultats changeaient pendant la fermeture.
            if std::mem::take(&mut e.a_effacer) {
                self.input.clear();
                retenir(ctx, e);
            }
            return;
        }
        e.a_effacer = true;
        let ecran = ctx.content_rect();
        egui::Area::new(id().with("voile"))
            .order(egui::Order::Foreground)
            .fixed_pos(ecran.min)
            .fade_in(false)
            .show(ctx, |ui| {
                let (r, clic) = ui.allocate_exact_size(ecran.size(), Sense::CLICK | Sense::DRAG);
                ui.painter()
                    .rect_filled(r, 0.0, style::voile(style::VOILE_PAGE * k));
                if clic.clicked() {
                    self.fermer_la_recherche(ctx, &mut e);
                }
            });

        let l = LARGEUR.min(ecran.width() - 2.0 * style::E24);
        let haut = ecran.top() + (ecran.height() * HAUT).max(style::E24);
        let place = ecran.bottom() - style::E24 - haut - CHAMP;
        let contenu = e.contenu.min(place);
        let h = style::suit(ctx, id().with("hauteur"), contenu);
        let panneau =
            Rect::from_min_size(pos2(ecran.center().x - l / 2.0, haut), vec2(l, CHAMP + h));
        let rep = egui::Area::new(id().with("panneau"))
            .order(egui::Order::Tooltip)
            .fixed_pos(panneau.min)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_opacity(k);
                ui.allocate_exact_size(panneau.size(), Sense::CLICK | Sense::DRAG);
                c::fond_flottant(ui.painter(), panneau);
                self.panneau_ui(ui, ctx, panneau, place, &mut e);
            });
        // Il grandit un peu en arrivant, depuis son bord haut.
        if k < 1.0 {
            let s = DEPART + (1.0 - DEPART) * k;
            let origine = panneau.center_top().to_vec2();
            let recul = vec2(0.0, -GLISSE * (1.0 - k));
            let t = egui::emath::TSTransform::new(origine * (1.0 - s) + recul, s);
            ctx.transform_layer_shapes(rep.response.layer_id, t);
        }
        retenir(ctx, e);
    }

    fn fermer_la_recherche(&self, ctx: &egui::Context, e: &mut Etat) {
        e.ouverte = false;
        ctx.memory_mut(|m| m.surrender_focus(id()));
    }

    fn panneau_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, r: Rect, place: f32, e: &mut Etat) {
        // Un menu du clic droit ouvert garde le clavier : Échap ne ferme que lui.
        let touches = if e.ouverte && !egui::Popup::is_any_open(ctx) {
            Touches::lire(ctx)
        } else {
            Touches::default()
        };
        let (champ, reste) = r.split_top_bottom_at_y(r.top() + CHAMP);
        if self.champ_central(ui, champ, e.ajouter) {
            e.deplace = false;
            e.valide = None;
        }
        if std::mem::take(&mut e.main) || (e.ouverte && !ctx.memory(|m| m.has_focus(id()))) {
            // Le clavier reste au champ tant que la recherche est ouverte.
            ctx.memory_mut(|m| m.request_focus(id()));
        }
        let vide = self.input.trim().is_empty();
        if e.ouverte {
            let deja = self.multi.iter().filter(|_| e.ajouter);
            e.deja = deja.map(|s| s.login.clone()).collect();
        }
        let mut trouvees = self.trouvees(ctx, vide, e.ajouter, &e.deja);
        if !vide {
            let nom = crate::login::normalize(&self.input).unwrap_or_default();
            let favoris = &self.settings.favorites;
            let sienne = |l: &str| {
                let est = |c: &String| c == l;
                favoris.iter().any(est)
                    || self.followed.iter().any(est)
                    || self.history.items.iter().any(est)
            };
            let familiere = sienne(&nom) || self.spectateurs_de(&nom).is_some();
            // Une ou deux lettres : le début d'un nom, plutôt qu'une chaîne inconnue qui s'appelle ainsi.
            // Twitch propose les chaînes regardées, pas les noms déposés et jamais utilisés : pour « jlremmy », il ne propose que
            // `jlremy` ; pour un nom pas fini, la chaîne qui le continue. L'inconnue de ce nom vient juste après.
            let proposee = self.suggestions.iter().any(|s| s.login == nom);
            let connue = nom.len() >= NOM_MIN && self.chaine_connue(&nom);
            let existe = connue && (proposee || !trouvees.une_autre_est_probable(&self.input));
            if connue {
                trouvees.rapprocher_l_exacte(&nom);
            }
            let connues = Connues {
                familiere,
                existe,
                proposee,
                favoris,
                sienne: &sienne,
                abonnes: &|l| self.abonnes_de(l),
            };
            let rang = trouvees.par_defaut(&self.input, &connues);
            trouvees.mettre_en_tete(rang);
        }
        // Rang du premier live.
        let avant_lives = usize::from(trouvees.tete.is_some());
        let (lives, total) = (&trouvees.lives, trouvees.total());
        let debut = e.choix;
        if !e.deplace {
            e.choix = 0;
        }
        let dedans = reste.width() - 2.0 * style::E16;
        let (par_ligne, _) = c::colonnes(dedans);
        let avant = e.choix;
        let tete = trouvees.tete.is_some();
        e.choix = deplacer_sous(tete, avant, &touches, lives.len(), total, par_ligne);
        e.deplace |= e.choix != avant;
        let bouge = e.choix != debut;
        let trait_ = style::palette().trait_;
        let x = champ.x_range().shrink(style::E16);
        ui.painter()
            .hline(x, champ.bottom(), (style::TRAIT, trait_));
        // La barre est sur ce trait : elle ne pousse rien, même quand des résultats sont déjà là.
        let etat = if vide || self.twitch_injoignable {
            c::Etat::Arrete
        } else if self.recherche_en_cours() {
            c::Etat::EnCours(c::Rythme::RECHERCHE)
        } else {
            c::Etat::Arrive
        };
        if let Some(a) = c::chargement(ctx, id(), etat) {
            let y = egui::Rangef::point(champ.bottom()).expand(style::TRAIT_FORT / 2.0);
            c::barre(ui.painter(), Rect::from_x_y_ranges(x, y), &a, false);
        }

        // La souris désigne aussi, quand elle bouge : jamais deux éléments désignés à la fois.
        let souris_bouge = ctx.input(|i| i.pointer.delta() != Vec2::ZERO);
        let mut sous_la_souris = None;
        let mut choisie = None;
        let mut retirer = None;
        let mut demande = Demande::default();
        let dans = egui::UiBuilder::new().max_rect(reste);
        ui.scope_builder(dans, |ui| {
            ui.set_clip_rect(reste);
            let zone = egui::ScrollArea::vertical()
                .id_salt("trouvees")
                .scroll_bar_rect(style::defilement_dans(reste, style::R_LISTE))
                .max_height(place)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    egui::Frame::NONE.inner_margin(style::E16).show(ui, |ui| {
                        if total == 0 {
                            let t = if self.twitch_injoignable {
                                tr("Impossible de joindre Twitch. Vérifiez votre connexion.")
                            } else if vide {
                                tr("Tapez le nom d'une chaîne.")
                            } else if self.recherche_en_cours() {
                                tr("Recherche…")
                            } else {
                                tr("Aucune chaîne trouvée.")
                            };
                            c::texte(ui, Texte::Second, t);
                            return;
                        }
                        // Des résultats connus d'avance, ou le nom tapé : ils ne disent pas que rien n'a été cherché.
                        if self.twitch_injoignable {
                            let t = tr("Impossible de joindre Twitch. Vérifiez votre connexion.");
                            c::texte(ui, Texte::Corps, t);
                            ui.add_space(style::E16);
                        }
                        // Une ligne : la souris la désigne, le clavier la fait défiler jusqu'à la vue.
                        let suivre = |ui: &Ui, rang: usize, haut: f32, dessus: bool| {
                            if bouge && e.choix == rang {
                                let bas = Pos2::new(reste.left(), ui.cursor().top());
                                let ligne = Rect::from_min_max(pos2(reste.left(), haut), bas);
                                ui.scroll_to_rect(ligne, None);
                            }
                            (dessus && souris_bouge).then_some(rang)
                        };
                        if let Some(t) = &trouvees.tete {
                            let haut = ui.cursor().top();
                            let (dessus, clic) = match t {
                                Choisi::Jeu(j) => self.jeu_propose(ui, j, e.choix == 0),
                                Choisi::Chaine(l) => {
                                    let (dessus, clic, _) =
                                        self.proposition(ui, l, e.choix == 0, &mut demande);
                                    (dessus, clic)
                                }
                            };
                            sous_la_souris = sous_la_souris.or(suivre(ui, 0, haut, dessus));
                            if clic {
                                choisie = Some(t.clone());
                            }
                            ui.add_space(style::E16);
                        }
                        if !lives.is_empty() {
                            let t = if trouvees.populaires {
                                tr("Populaires en ce moment")
                            } else if vide {
                                tr("Vos chaînes en direct")
                            } else {
                                tr("En direct")
                            };
                            c::texte(ui, Texte::Second, t);
                            ui.add_space(style::E12);
                            c::grille(ui, lives.len(), |ui, l, i| {
                                let v = &lives[i];
                                let carte = c::Carte {
                                    apercu: v.thumb,
                                    photo: v.avatar,
                                    titre: &v.title,
                                    nom: &v.login,
                                    jeu: &v.game,
                                    spectateurs: v.viewers,
                                    contour: if e.choix == avant_lives + i {
                                        c::Contour::Toujours
                                    } else {
                                        c::Contour::Jamais
                                    },
                                };
                                let r = c::carte(ui, l, &carte);
                                self.menu_chaine(&r, &v.login, &mut demande);
                                if bouge && e.choix == avant_lives + i {
                                    r.scroll_to_me(None);
                                }
                                if r.hovered() && souris_bouge {
                                    sous_la_souris = Some(avant_lives + i);
                                }
                                if r.clicked() {
                                    choisie = Some(Choisi::Chaine(v.login.clone()));
                                }
                            });
                        }
                        if !trouvees.jeux.is_empty() {
                            if !lives.is_empty() {
                                ui.add_space(style::E20);
                            }
                            c::texte(ui, Texte::Second, tr("Catégories"));
                            ui.add_space(style::E4);
                            ui.spacing_mut().item_spacing.y = style::ENTRE_LIGNES;
                        }
                        for (i, j) in trouvees.jeux.iter().enumerate() {
                            let rang = avant_lives + lives.len() + i;
                            let haut = ui.cursor().top();
                            let (dessus, clic) = self.jeu_propose(ui, j, e.choix == rang);
                            sous_la_souris = sous_la_souris.or(suivre(ui, rang, haut, dessus));
                            if clic {
                                choisie = Some(Choisi::Jeu(j.clone()));
                            }
                        }
                        let autres = &trouvees.chaines;
                        if autres.is_empty() {
                            return;
                        }
                        if !lives.is_empty() || !trouvees.jeux.is_empty() {
                            ui.add_space(style::E20);
                        }
                        let t = if vide {
                            tr("Récents")
                        } else if autres.iter().all(|l| self.hors_ligne(l)) {
                            tr("Hors ligne")
                        } else {
                            tr("Résultats")
                        };
                        c::texte(ui, Texte::Second, t);
                        ui.add_space(style::E4);
                        ui.spacing_mut().item_spacing.y = style::ENTRE_LIGNES;
                        for (i, l) in autres.iter().enumerate() {
                            let rang = avant_lives + lives.len() + trouvees.jeux.len() + i;
                            let haut = ui.cursor().top();
                            let (dessus, clic, croix) =
                                self.proposition(ui, l, e.choix == rang, &mut demande);
                            sous_la_souris = sous_la_souris.or(suivre(ui, rang, haut, dessus));
                            if clic {
                                choisie = Some(Choisi::Chaine(l.clone()));
                            }
                            if croix {
                                retirer = Some(l.clone());
                            }
                        }
                    });
                });
            e.contenu = zone.content_size.y;
        });
        if let Some(i) = sous_la_souris {
            e.choix = i;
            e.deplace = true;
        }
        let heure = ctx.input(|i| i.time);
        if touches.valider {
            e.valide = Some(heure);
        }
        // Entrée ouvre la même chaîne qu'on soit rapide ou non : les résultats sont attendus un moment.
        let attendre = |t: f64| !e.deplace && !vide && heure - t < ATTENTE;
        if let Some(t) = e.valide {
            if attendre(t) && self.recherche_en_cours() {
                ctx.request_repaint_after(Duration::from_millis(50));
            } else {
                e.valide = None;
                let tape = || crate::login::normalize(&self.input).map(Choisi::Chaine);
                choisie = trouvees.au_rang(e.choix).or_else(tape);
            }
        }
        if demande.multi.is_some() {
            self.fermer_la_recherche(ctx, e);
        }
        self.appliquer_demande(ctx, demande);
        if let Some(l) = retirer {
            self.retirer_de_l_historique(&l);
        } else if let Some(choisi) = choisie.filter(|_| e.ouverte) {
            match choisi {
                Choisi::Chaine(l) if self.n_existe_pas(&l) => {
                    // La recherche reste ouverte, pour corriger.
                    self.dire(tr("Cette chaîne n'existe pas."));
                }
                Choisi::Chaine(l) => {
                    self.choisir_recherche(&l);
                    self.fermer_la_recherche(ctx, e);
                    if e.ajouter {
                        self.multi_add(ctx, l);
                    } else {
                        self.start_watch(ctx, l);
                    }
                }
                Choisi::Jeu(j) => {
                    self.fermer_la_recherche(ctx, e);
                    self.parcourir.cherchees.retain(|c| c.nom != j.nom);
                    self.parcourir.cherchees.push(j.clone());
                    self.ouvrir_categorie(ctx, j.nom);
                }
            }
        } else if touches.fermer {
            self.fermer_la_recherche(ctx, e);
        }
    }

    /// Loupe, texte en grand, et « Échap » pour rappeler comment sortir. Vrai si le texte a changé.
    fn champ_central(&mut self, ui: &mut Ui, r: Rect, ajouter: bool) -> bool {
        let pal = style::palette();
        let p = ui.painter().clone();
        let loupe = Rect::from_center_size(
            pos2(r.left() + style::E16 + style::ICONE / 2.0, r.center().y),
            Vec2::splat(style::ICONE),
        );
        icones::dessiner(&p, loupe, Icone::Recherche, pal.discret);
        let echap = tr("Échap");
        let l = c::largeur_texte(ui, echap, Texte::Second);
        let touche = Rect::from_center_size(
            pos2(r.right() - style::E16 - l / 2.0 - style::E8, r.center().y),
            vec2(l + 2.0 * style::E8, style::E24),
        );
        p.rect_filled(touche, style::R_PILULE, pal.puce);
        let g = pos2(touche.left() + style::E8, r.center().y);
        c::ligne(&p, g, echap, Texte::Second, pal.discret, l + style::TRAIT);
        let zone = Rect::from_min_max(
            pos2(loupe.right() + style::E12, r.top()),
            pos2(touche.left() - style::E12, r.bottom()),
        );
        ui.visuals_mut().text_cursor.stroke.color = pal.texte;
        let mut saisie = std::mem::take(&mut self.input);
        let rep = ui.put(
            zone,
            egui::TextEdit::singleline(&mut saisie)
                .id(id())
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .font(Texte::Section.police())
                .text_color(pal.texte)
                .align(egui::Align2::LEFT_CENTER)
                .lock_focus(true)
                .desired_width(zone.width()),
        );
        self.input = saisie;
        let nom = if ajouter {
            tr("Ajouter une chaîne")
        } else {
            tr("Rechercher une chaîne")
        };
        ui.ctx().accesskit_node_builder(id(), |n| n.set_label(nom));
        if self.input.is_empty() {
            let g = zone.left_center();
            c::ligne(&p, g, nom, Texte::Section, pal.discret, zone.width());
        }
        rep.changed()
    }

    fn n_existe_pas(&self, login: &str) -> bool {
        let statut = self.status_cache.get(login).map(|(_, s)| s);
        matches!(statut, Some(crate::twitch::LiveStatus::Missing))
    }

    /// Des réponses de Twitch manquent encore pour le texte tapé : suggestions, statut du nom exact, catégories.
    fn recherche_en_cours(&self) -> bool {
        let fragment = crate::twitch::suggest_fragment(&self.input).unwrap_or_default();
        let nom = crate::login::normalize(&self.input).filter(|l| l.len() >= NOM_MIN);
        self.suggest_inflight
            || fragment != self.suggest_for
            || nom.is_some_and(|l| !self.status_cache.contains_key(&l))
            || (nom_de_jeu(&self.input) && !self.jeux_cherches.a_jour())
    }

    /// Ce qu'il y a à montrer. Avant d'avoir tapé : les siennes, puis les récentes ; sinon les lives populaires. Pour `ajouter`,
    /// celles déjà dans le multistream (`affichees`) n'y sont pas, ni les catégories.
    fn trouvees(
        &mut self,
        ctx: &egui::Context,
        vide: bool,
        ajouter: bool,
        affichees: &[String],
    ) -> Trouvees {
        if vide {
            let siens = self.lives_barre().into_iter().map(|v| v.login);
            let siens = siens.filter(|l| !affichees.contains(l)).take(LIVES);
            let siens: Vec<String> = siens.collect();
            let caches = &self.settings.search_hidden;
            let recents = self.history.items.iter().filter(|l| {
                !siens.contains(l)
                    && !affichees.contains(l)
                    && !caches.contains(l)
                    && self.spectateurs_de(l).is_none()
            });
            let chaines: Vec<String> = recents.take(RECENTS).cloned().collect();
            let mut lives = self.live_infos(siens, true);
            let populaires = lives.is_empty() && chaines.is_empty();
            if populaires {
                lives = self.live_populaires(ctx);
                lives.retain(|v| !affichees.contains(&v.login));
                lives.truncate(LIVES);
            }
            lives.sort_by_key(|v| std::cmp::Reverse(v.viewers));
            return Trouvees {
                tete: None,
                lives,
                populaires,
                chaines,
                jeux: Vec::new(),
            };
        }
        let mut lives = Vec::new();
        let mut autres = Vec::new();
        let noms = self.propositions().into_iter();
        for l in noms.filter(|l| !affichees.contains(l)) {
            let Some(viewers) = self.spectateurs_de(&l) else {
                // Une ou deux lettres : ce n'est pas encore un nom de chaîne.
                let nom = l.len() >= NOM_MIN && !self.n_existe_pas(&l);
                if nom || self.chaine_connue(&l) {
                    autres.push(l);
                }
                continue;
            };
            // Titre et jeu sont connus pour les chaînes déjà relevées ; les autres ont leur image, leur photo et leurs
            // spectateurs.
            let connue = self.live_infos(vec![l.clone()], true).pop();
            lives.push(connue.unwrap_or_else(|| {
                LiveInfo {
                    viewers,
                    game: String::new(),
                    title: String::new(),
                    avatar: self.avatars.get(&l),
                    thumb: self
                        .settings
                        .show_thumbnails
                        .then(|| self.thumbs.get(&l))
                        .flatten(),
                    login: l,
                }
            }));
        }
        let jeux = self.jeux_cherches.trouves().filter(|_| !ajouter);
        Trouvees {
            tete: None,
            jeux: jeux.take(JEUX).cloned().collect(),
            lives,
            populaires: false,
            chaines: autres,
        }
    }

    /// Une catégorie proposée : jaquette, nom, spectateurs. Rend (souris dessus, clic).
    fn jeu_propose(&mut self, ui: &mut Ui, j: &Categorie, choisi: bool) -> (bool, bool) {
        let pal = style::palette();
        let taille = vec2(ui.available_width(), H_PROPOSITION);
        let (r, rep) = ui.allocate_exact_size(taille, Sense::CLICK);
        let nom = &j.affiche;
        rep.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, choisi, nom));
        let r = r.expand2(vec2(style::E8, 0.0));
        if choisi {
            c::fond_ligne(ui, &rep, r, c::Ligne::Choisie);
        }
        let image = self.image_de(j);
        let p = ui.painter();
        let y = r.center().y;
        let coin = pos2(r.left() + style::E8, y - JAQUETTE.y / 2.0);
        let place = Rect::from_min_size(coin, JAQUETTE);
        c::petite_jaquette(p, place, image);
        let nb = crate::login::format_viewers(j.spectateurs);
        let g = c::mise_en_page(p, &nb, Texte::Second, pal.discret, f32::INFINITY, 1);
        let droite = r.right() - style::E8 - g.size().x;
        p.galley(pos2(droite, y - g.size().y / 2.0), g, pal.discret);
        let x = place.right() + style::E10;
        let l = droite - style::E8 - x;
        c::ligne(p, pos2(x, y), nom, Texte::Fort, pal.texte, l);
        (rep.contains_pointer(), rep.clicked())
    }

    /// Une chaîne proposée : photo, nom, spectateurs ou « Hors ligne », et la croix pour l'oublier. Son fond
    /// déborde pour que sa photo soit sous celles des cartes. Rend (souris dessus, clic, croix).
    fn proposition(
        &mut self,
        ui: &mut Ui,
        l: &str,
        choisie: bool,
        demande: &mut Demande,
    ) -> (bool, bool, bool) {
        let pal = style::palette();
        let (r, rep) =
            ui.allocate_exact_size(vec2(ui.available_width(), H_PROPOSITION), Sense::CLICK);
        rep.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, choisie, l));
        if self.chaine_connue(l) || self.settings.favorites.iter().any(|f| f == l) {
            self.menu_chaine(&rep, l, demande);
        }
        let r = r.expand2(vec2(style::E8, 0.0));
        if choisie {
            c::fond_ligne(ui, &rep, r, c::Ligne::Choisie);
        }
        let a = Rect::from_center_size(
            pos2(r.left() + style::E8 + style::PHOTO_MINI / 2.0, r.center().y),
            Vec2::splat(style::PHOTO_MINI),
        );
        let photo = if self.chaine_connue(l) {
            self.avatars.get(l)
        } else {
            None
        };
        c::photo(ui.painter(), a, photo, l);
        let mut droite = r.right() - style::E8;
        let mut croix = false;
        // Seulement dans « Récents » : parmi des résultats, elle ne retirerait rien de ce qu'on voit.
        if self.input.trim().is_empty() && self.history.items.iter().any(|h| h == l) {
            let z = Rect::from_center_size(
                pos2(r.right() - style::E20, r.center().y),
                Vec2::splat(style::E24),
            );
            let nom = tr("Retirer de l'historique");
            let b = c::croix(ui, z.center(), rep.id.with("croix"), nom);
            croix = c::aide(b, nom).clicked();
            droite = z.left() - style::E8;
        }
        let etat = match self.spectateurs_de(l) {
            Some(v) => crate::login::format_viewers(v),
            None if self.hors_ligne(l) => tr("Hors ligne").to_owned(),
            None => String::new(),
        };
        let g = c::mise_en_page(
            ui.painter(),
            &etat,
            Texte::Second,
            pal.discret,
            f32::INFINITY,
            1,
        );
        droite -= g.size().x;
        let y = r.center().y - g.size().y / 2.0;
        ui.painter().galley(pos2(droite, y), g, pal.discret);
        let x = a.right() + style::E10;
        c::ligne(
            ui.painter(),
            pos2(x, r.center().y),
            l,
            Texte::Fort,
            pal.texte,
            droite - style::E8 - x,
        );
        (rep.contains_pointer(), rep.clicked() && !croix, croix)
    }
}

/// Le texte peut être cherché parmi les catégories.
fn nom_de_jeu(texte: &str) -> bool {
    crate::twitch::jeu_cherche(texte).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// « Entrée » sans rien avoir choisi : le nom exact d'abord, même hors ligne, puis la catégorie, puis un favori.
    #[test]
    fn entree_ouvre_ce_qui_est_ecrit() {
        let live = |l: &str| LiveInfo {
            login: l.into(),
            viewers: 1,
            game: String::new(),
            title: String::new(),
            avatar: None,
            thumb: None,
        };
        let jeu = |n: &str| Categorie {
            nom: n.into(),
            affiche: n.into(),
            spectateurs: 1,
            jaquette: String::new(),
        };
        let mut t = Trouvees {
            tete: None,
            lives: vec![live("zephyro_247"), live("zeraora")],
            populaires: false,
            jeux: vec![jeu("Zera"), jeu("Zero")],
            chaines: vec!["zephyro".into(), "zerax".into(), "zero".into()],
        };
        let favoris = ["zerax".to_owned()];
        let selon = |t: &Trouvees, x: &str, familiere, existe, favoris: &[String]| {
            let c = Connues {
                familiere,
                existe,
                proposee: false,
                favoris,
                sienne: &|l| favoris.iter().any(|f| f == l),
                abonnes: &|_| None,
            };
            t.par_defaut(x, &c)
        };
        let va = |x: &str, familiere, existe, f: &[String]| selon(&t, x, familiere, existe, f);
        assert_eq!(va("ZephyrO", true, true, &favoris), 4, "connue, hors ligne");
        assert_eq!(
            va("@zephyro", false, true, &[]),
            4,
            "inconnue, mais rien de mieux"
        );
        assert_eq!(
            va("zero", false, true, &favoris),
            3,
            "la catégorie avant un inconnu"
        );
        assert_eq!(
            va("zero", true, true, &favoris),
            6,
            "sauf si on connaît la chaîne"
        );
        assert_eq!(
            va("zephyro", false, true, &favoris),
            4,
            "un favori sans rapport ne passe pas devant"
        );
        assert_eq!(
            va("zera", false, true, &favoris),
            2,
            "la catégorie de ce nom"
        );
        assert_eq!(va("zer", false, false, &favoris), 5, "un favori");
        assert_eq!(va("zer", false, false, &[]), 1, "le premier live proche");
        assert_eq!(va("zephyro_2", false, false, &[]), 0, "un live");
        assert_eq!(va("zep hyro", false, false, &[]), 4, "à une espace près");
        assert_eq!(va("zeph", false, false, &[]), 0, "en direct de préférence");
        assert_eq!(
            va("zerax_", false, false, &[]),
            5,
            "hors ligne, mais proche"
        );
        assert_eq!(selon(&Trouvees::default(), "zer", true, true, &favoris), 0);

        // Une faute, ou un nom pas fini ; mais pas un nom qui n'est que dans d'autres, ni un nom sans rien d'approchant.
        for texte in ["zephiro", "zeraxx", "zephyro", "zeph"] {
            assert!(t.une_autre_est_probable(texte), "{texte}");
        }
        assert!(!t.une_autre_est_probable("phyro") && !t.une_autre_est_probable("qqq"));

        // Le nom exact, que Twitch ne propose pas : juste après celui qu'« Entrée » ouvre.
        let mut court = Trouvees {
            chaines: vec!["zephyros".into(), "zephyrus".into(), "zephyro".into()],
            ..Default::default()
        };
        court.rapprocher_l_exacte("zephyro");
        court.mettre_en_tete(selon(&court, "zephyro", false, false, &[]));
        assert_eq!(court.chaines, ["zephyros", "zephyro", "zephyrus"]);
        // On la connaît, ou Twitch la propose : elle reste première.
        court.mettre_en_tete(selon(&court, "zephyro", false, true, &[]));
        assert_eq!(court.chaines, ["zephyro", "zephyros", "zephyrus"]);

        // Il passe en tête, et rien ne se perd.
        let total = t.total();
        t.mettre_en_tete(4);
        assert_eq!(t.au_rang(0), Some(Choisi::Chaine("zephyro".into())));
        assert_eq!(t.au_rang(1), Some(Choisi::Chaine("zephyro_247".into())));
        assert_eq!(t.au_rang(6), Some(Choisi::Chaine("zero".into())));
        assert_eq!((t.total(), t.au_rang(7)), (total, None));
    }

    /// Une catégorie dont on tape le premier mot, et une grande chaîne hors ligne, passent devant une petite sans rapport.
    #[test]
    fn entree_ne_s_arrete_pas_a_un_petit_live() {
        let t = |lives: &[&str], jeux: &[&str], chaines: &[&str]| Trouvees {
            lives: lives
                .iter()
                .map(|l| LiveInfo {
                    login: l.to_string(),
                    viewers: 1,
                    game: String::new(),
                    title: String::new(),
                    avatar: None,
                    thumb: None,
                })
                .collect(),
            jeux: jeux
                .iter()
                .map(|n| Categorie {
                    nom: n.to_string(),
                    affiche: n.to_string(),
                    spectateurs: 1,
                    jaquette: String::new(),
                })
                .collect(),
            chaines: chaines.iter().map(|l| l.to_string()).collect(),
            ..Default::default()
        };
        let abonnes = |l: &str| match l {
            "vega0" => Some(2_000_000),
            "orion" => Some(1_600_000),
            "vegalite" | "orion_247" => Some(30_000),
            _ => None,
        };
        let ouvre = |t: &Trouvees, texte: &str, proposee, siennes: &[&str]| {
            let favoris: Vec<String> = siennes.iter().map(|s| s.to_string()).collect();
            let c = Connues {
                familiere: false,
                existe: proposee,
                proposee,
                favoris: &favoris,
                sienne: &|l| siennes.contains(&l),
                abonnes: &abonnes,
            };
            match t.au_rang(t.par_defaut(texte, &c)) {
                Some(Choisi::Chaine(l)) => l,
                Some(Choisi::Jeu(j)) => j.nom,
                None => String::new(),
            }
        };
        // Le début d'une catégorie, contre une chaîne qui a seulement ce mot dedans, ou qui commence ainsi mais hors ligne.
        let ligue = t(&["maligue"], &["Ligue des Mages"], &["liguedesmages_jp"]);
        assert_eq!(ouvre(&ligue, "ligue", false, &[]), "Ligue des Mages");
        assert_eq!(ouvre(&ligue, "ligu", false, &[]), "liguedesmages_jp");
        let sienne = ouvre(&ligue, "ligue", false, &["liguedesmages_jp"]);
        assert_eq!(sienne, "liguedesmages_jp", "la sienne d'abord");
        // Les chaînes dont le nom commence par le texte restent devant les catégories.
        let live = t(&["ligueur"], &["Ligue des Mages"], &[]);
        assert_eq!(ouvre(&live, "ligue", false, &[]), "ligueur");
        // Une grande chaîne hors ligne, contre un petit live au nom aussi proche.
        let vega = t(&["vegalite"], &[], &["vega0"]);
        assert_eq!(ouvre(&vega, "vega", false, &[]), "vega0", "le même nom");
        assert_eq!(ouvre(&vega, "veg", false, &[]), "vega0");
        assert_eq!(ouvre(&vega, "veg", false, &["vegalite"]), "vegalite");
        // Le nom exact d'une grande chaîne, contre un favori qui commence ainsi.
        let orion = t(&["orion_247"], &[], &["orion"]);
        assert_eq!(ouvre(&orion, "orion", true, &["orion_247"]), "orion");
        assert_eq!(ouvre(&orion, "ori", false, &["orion_247"]), "orion_247");
    }

    /// Une ligne en tête, deux rangées de cartes, puis une ligne : les flèches passent par toutes.
    #[test]
    fn fleches_avec_une_tete() {
        let va = |de, rangee| {
            let t = Touches {
                rangee,
                ..Default::default()
            };
            deplacer_sous(true, de, &t, 5, 7, 3)
        };
        assert_eq!([va(0, 1), va(1, 1), va(4, 1), va(6, 1)], [1, 4, 6, 6]);
        assert_eq!([va(6, -1), va(4, -1), va(3, -1), va(0, -1)], [5, 1, 0, 0]);
        let bas = Touches {
            rangee: 1,
            ..Default::default()
        };
        assert_eq!(deplacer_sous(true, 0, &bas, 0, 1, 3), 0, "elle est seule");
    }

    /// Cinq cartes sur trois colonnes, puis deux lignes : Tab passe partout et fait le tour ; les flèches vont de rangée en rangée.
    #[test]
    fn deplacement_au_clavier() {
        let tab = |pas| Touches {
            pas,
            ..Default::default()
        };
        let fleche = |rangee| Touches {
            rangee,
            ..Default::default()
        };
        let va = |de, t: Touches| deplacer(de, &t, 5, 7, 3);
        assert_eq!([va(0, tab(1)), va(6, tab(1)), va(0, tab(-1))], [1, 0, 6]);
        assert_eq!([va(0, fleche(1)), va(2, fleche(1))], [3, 4]);
        assert_eq!(
            [va(3, fleche(1)), va(5, fleche(1)), va(6, fleche(1))],
            [5, 6, 6]
        );
        assert_eq!(
            [va(6, fleche(-1)), va(5, fleche(-1)), va(4, fleche(-1))],
            [5, 4, 1]
        );
        assert_eq!(va(1, fleche(-1)), 1);
        assert_eq!(deplacer(3, &fleche(1), 0, 0, 3), 0);
        assert_eq!(deplacer(0, &fleche(-1), 0, 2, 3), 0, "que des lignes");
        assert_eq!(
            deplacer(9, &tab(0), 2, 2, 3),
            1,
            "moins de résultats qu'avant"
        );
    }
}
