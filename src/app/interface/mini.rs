//! Mini-lecteur : le live continue dans une carte posée sur la page quand on quitte le lecteur. On la porte, elle se colle aux
//! bords ; on tire ses bords pour l'agrandir, et trop grande, elle redevient le lecteur. Un clic l'ouvre.
use super::composants::{self as c, Role};
use super::icones::Icone;
use super::style::{self, Texte};
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{
    emath::GuiRounding, pos2, vec2, CornerRadius, Pos2, Rect, Response, Sense, Ui, Vec2,
};

/// Largeur de la vidéo : au départ, et au moins (les boutons posés dessus ne se touchent pas).
const LARGEUR: f32 = 320.0;
const LARGEUR_MIN: f32 = 240.0;
const FORMAT: f32 = 16.0 / 9.0;
/// Autour de la vidéo, dans la carte : ses coins restent parallèles à ceux de la carte.
const BORD: f32 = style::MARGE_LISTE as f32;
/// Sous la vidéo : photo, titre et son.
const PIED: f32 = style::PHOTO_CARTE + 2.0 * style::E8;
/// Le jeu s'ajoute au nom de la chaîne à partir de cette largeur de texte.
const AVEC_JEU: f32 = 200.0;
/// Entre la carte et les bords de la page.
const AUTOUR: f32 = style::MARGE;
/// Plus grande que cette part de la page, elle redevient le lecteur.
const PART_MAX: f32 = 0.85;
/// Lâchée à cette part d'un coin, elle s'y colle.
const AIMANT: f32 = 0.12;
/// Largeur sensible des bords qu'on tire ; le double pour le coin.
const PRISE: f32 = 12.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Sens {
    Cote,
    Hauteur,
    Coin,
}

/// Bord tiré : l'écart entre la souris et lui, le coin qui ne bouge pas, et de quel côté on tire.
#[derive(Clone, Copy)]
struct Tirage {
    sens: Sens,
    prise: Vec2,
    fixe: Pos2,
    a_gauche: bool,
    en_haut: bool,
}

#[derive(Clone, Copy)]
enum Geste {
    Repos,
    /// Portée : l'écart entre la souris et son coin.
    Portee(Vec2),
    Tiree(Tirage),
}

/// Ce qui passe d'une image à l'autre.
#[derive(Clone, Copy)]
struct Etat {
    carte: Rect,
    /// Où elle va, quand elle y va seule.
    vers: Option<Rect>,
    zone: Rect,
    passe: u64,
    geste: Geste,
}

/// Dernière place de la vidéo, dans la page du lecteur ou dans la carte : l'une part de là où était l'autre.
#[derive(Clone, Copy)]
struct Place {
    video: Rect,
    dans_la_carte: bool,
    passe: u64,
}

fn id_etat() -> egui::Id {
    egui::Id::unique("mini_lecteur")
}

fn id_place() -> egui::Id {
    egui::Id::unique("place_de_la_video")
}

/// Deux passes au plus : c'était à l'image d'avant.
fn recente(ctx: &egui::Context, passe: u64) -> bool {
    ctx.cumulative_pass_nr().saturating_sub(passe) <= 2
}

fn retenir_la_place(ctx: &egui::Context, video: Rect, dans_la_carte: bool) {
    let place = Place {
        video,
        dans_la_carte,
        passe: ctx.cumulative_pass_nr(),
    };
    ctx.data_mut(|d| d.insert_temp(id_place(), place));
}

/// Où était la vidéo juste avant, si elle était dans l'autre.
fn vient_de(ctx: &egui::Context, la_carte: bool) -> Option<Rect> {
    let p: Place = ctx.data(|d| d.get_temp(id_place()))?;
    (p.dans_la_carte == la_carte && recente(ctx, p.passe)).then_some(p.video)
}

/// `de` rapproché de `vers`, en ralentissant ; `vers` quand il y est presque.
pub(super) fn rapprocher(ctx: &egui::Context, de: Rect, vers: Rect) -> Rect {
    let k = style::pas(ctx, style::GLISSEMENT);
    let r = Rect::from_min_max(de.min.lerp(vers.min, k), de.max.lerp(vers.max, k));
    let ecart = (r.min - vers.min).length().max((r.max - vers.max).length());
    if ecart < 0.5 {
        return vers;
    }
    ctx.request_repaint();
    r
}

/// Page du lecteur : la vidéo y arrive depuis la carte. Rend sa place à cette image.
pub(super) fn arrivee_du_mini(ctx: &egui::Context, vers: Rect, bouge: bool) -> Rect {
    let cle = id_place().with("arrivee");
    let en_route = ctx.data(|d| d.get_temp::<(Rect, u64)>(cle));
    let en_route = en_route
        .filter(|(_, passe)| recente(ctx, *passe))
        .map(|(r, _)| r);
    let r = match vient_de(ctx, true).or(en_route).filter(|_| bouge) {
        Some(de) => rapprocher(ctx, de, vers),
        None => vers,
    };
    if r != vers {
        let passe = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(cle, (r, passe)));
    }
    retenir_la_place(ctx, r, false);
    r
}

/// Taille de la carte pour une vidéo de largeur `l`.
fn taille(l: f32) -> Vec2 {
    vec2(l + 2.0 * BORD, (l / FORMAT).round() + BORD + PIED)
}

/// La vidéo dans cette carte.
fn video_de(carte: Rect) -> Rect {
    Rect::from_min_max(
        carte.min + Vec2::splat(BORD),
        pos2(carte.right() - BORD, carte.bottom() - PIED),
    )
}

/// Largeurs permises de la vidéo dans `zone` (au moins, au plus).
fn largeurs(zone: Rect) -> (f32, f32) {
    let max = (PART_MAX * zone.width() - 2.0 * BORD)
        .min((PART_MAX * zone.height() - BORD - PIED) * FORMAT)
        .max(1.0);
    (LARGEUR_MIN.min(max), max)
}

/// Où peut aller le coin haut gauche de la carte.
fn course(zone: Rect, taille: Vec2) -> Rect {
    let libre = zone.shrink(AUTOUR);
    let max = libre.max - taille;
    Rect::from_min_max(
        libre.min,
        pos2(max.x.max(libre.left()), max.y.max(libre.top())),
    )
}

fn part(v: f32, min: f32, max: f32) -> f32 {
    if max - min > 0.5 {
        ((v - min) / (max - min)).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

/// Place enregistrée (parts de la course, de 0 à 1) vers la carte, et l'inverse.
fn carte_a(zone: Rect, place: [f32; 2], taille: Vec2) -> Rect {
    let c = course(zone, taille);
    let [x, y] = place.map(|v| {
        if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            1.0
        }
    });
    let coin = pos2(egui::lerp(c.x_range(), x), egui::lerp(c.y_range(), y));
    Rect::from_min_size(coin, taille)
}

fn place_de(zone: Rect, coin: Pos2, taille: Vec2) -> [f32; 2] {
    let c = course(zone, taille);
    [
        part(coin.x, c.left(), c.right()),
        part(coin.y, c.top(), c.bottom()),
    ]
}

/// Lâchée : contre le bord le plus proche, ou dans le coin s'il est tout près. Jamais au milieu de la page.
fn collee(zone: Rect, coin: Pos2, taille: Vec2) -> [f32; 2] {
    let c = course(zone, taille);
    let p = coin.clamp(c.min, c.max);
    let aimant = |v: f32| {
        if v < AIMANT {
            0.0
        } else if v > 1.0 - AIMANT {
            1.0
        } else {
            v
        }
    };
    let [mut x, mut y] = place_de(zone, p, taille).map(aimant);
    let bords = [
        p.x - c.left(),
        c.right() - p.x,
        p.y - c.top(),
        c.bottom() - p.y,
    ];
    let proche = bords.iter().copied().fold(f32::INFINITY, f32::min);
    match bords.iter().position(|b| *b == proche) {
        Some(0) => x = 0.0,
        Some(1) => x = 1.0,
        Some(2) => y = 0.0,
        _ => y = 1.0,
    }
    [x, y]
}

impl Tirage {
    /// Largeur de vidéo voulue par la souris en `p`.
    fn largeur(&self, p: Pos2) -> f32 {
        let d = (p - self.prise - self.fixe).abs();
        let (x, y) = (d.x - 2.0 * BORD, (d.y - BORD - PIED) * FORMAT);
        match self.sens {
            Sens::Cote => x,
            Sens::Hauteur => y,
            Sens::Coin => x.max(y),
        }
    }

    /// Carte de cette taille : le coin opposé reste où il est.
    fn carte(&self, taille: Vec2) -> Rect {
        let x = if self.a_gauche {
            self.fixe.x - taille.x
        } else {
            self.fixe.x
        };
        let y = if self.en_haut {
            self.fixe.y - taille.y
        } else {
            self.fixe.y
        };
        Rect::from_min_size(pos2(x, y), taille)
    }
}

impl VelkaApp {
    /// Place à laisser en bas d'une page qui défile, pour que la carte n'en cache pas la fin.
    pub(super) fn reserve_du_mini(&self, ctx: &egui::Context) -> f32 {
        let en_bas = self.mini_visible() && self.settings.mini_pos[1] > 0.5;
        let etat = ctx.data(|d| d.get_temp::<Etat>(id_etat()));
        etat.filter(|_| en_bas)
            .map_or(0.0, |e| e.carte.height() + AUTOUR)
    }

    /// `page` : la page, sans le menu de gauche.
    pub(super) fn mini_ui(&mut self, ctx: &egui::Context, page: Rect) {
        let mut zone = page;
        zone.min.y += style::H_PRINCIPAL - AUTOUR / 2.0;
        let (min, max) = largeurs(zone);
        let voulue = self.settings.mini_width;
        let l = if voulue.is_finite() { voulue } else { LARGEUR };
        let t = taille(l.clamp(min, max));
        let cible = carte_a(zone, self.settings.mini_pos, t);
        let bouge = self.settings.motion_level() == 0;
        let avant = ctx
            .data(|d| d.get_temp::<Etat>(id_etat()))
            .filter(|e| recente(ctx, e.passe));
        let mut e = avant.unwrap_or(Etat {
            carte: vient_de(ctx, false).unwrap_or(cible),
            vers: None,
            zone,
            passe: 0,
            geste: Geste::Repos,
        });
        let (souris, appui) = ctx.input(|i| (i.pointer.interact_pos(), i.pointer.primary_down()));
        match (e.geste, souris.filter(|_| appui)) {
            (Geste::Portee(prise), Some(p)) => {
                let libre = Rect::from_min_max(zone.min, zone.max - t);
                let coin = (p - prise).clamp(libre.min, libre.max.max(libre.min));
                e.carte = Rect::from_min_size(coin, t);
            }
            (Geste::Portee(_), None) => {
                self.settings.mini_pos = collee(zone, e.carte.min, t);
                e.geste = Geste::Repos;
                ctx.request_repaint();
            }
            (Geste::Tiree(tirage), Some(p)) => {
                let l = tirage.largeur(p);
                if l > max {
                    self.restore_watch(ctx);
                    return;
                }
                let l = l.clamp(min, max).round();
                self.settings.mini_width = l;
                e.carte = tirage.carte(taille(l));
                self.settings.mini_pos = place_de(zone, e.carte.min, taille(l));
            }
            (Geste::Tiree(_), None) => e.geste = Geste::Repos,
            // La fenêtre change de taille : la carte la suit sans traîner.
            (Geste::Repos, _) if !bouge || e.zone != zone => e.carte = cible,
            (Geste::Repos, _) => e.carte = rapprocher(ctx, e.carte, cible),
        }
        e.vers = matches!(e.geste, Geste::Repos).then_some(cible);
        e.zone = zone;
        e.passe = ctx.cumulative_pass_nr();
        egui::Area::new(id_etat())
            .order(egui::Order::Middle)
            .fixed_pos(e.carte.min)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                super::reglages::taire(ui, self.view == View::Settings);
                let (r, rep) = ui.allocate_exact_size(e.carte.size(), Sense::click_and_drag());
                self.carte_ui(ui, ctx, r, &rep, &mut e);
            });
        ctx.data_mut(|d| d.insert_temp(id_etat(), e));
    }

    fn carte_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        r: Rect,
        rep: &Response,
        e: &mut Etat,
    ) {
        let Some((login, titre, jeu)) = self.ce_qu_on_regarde() else {
            return;
        };
        let nom = format!("{} {login}, {titre}", tr("Agrandir"));
        rep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &nom));
        let portee = matches!(e.geste, Geste::Portee(_));
        let k = c::souleve(ctx, id_etat(), portee);
        c::ombre_portee(ui.painter(), r, style::R_LISTE, k);
        let fond = c::fond_flottant(ui.painter(), r);
        let video = video_de(r).round_to_pixels(ctx.pixels_per_point());
        let coins = CornerRadius::same(style::R_LIGNE);
        ui.painter().rect_filled(video, coins, style::FOND_IMAGE);
        self.peindre_la_video(ui, ctx, video, e.vers.map(video_de));
        retenir_la_place(ctx, video, true);
        let erreur = self.raison_de_l_arret();
        let (joue, attente) = self.etat_de_la_video();
        // Comme dans le lecteur : en pause ou tant que rien ne joue, les commandes restent.
        let garder = !joue || self.paused;
        let au_repos = matches!(e.geste, Geste::Repos);
        // Tab sur la carte : à cette image, le focus l'a quittée et cherche le bouton suivant, qui doit être là.
        let clavier = c::au_clavier(ctx) || rep.lost_focus();
        let montrees = au_repos && (garder || ui.rect_contains_pointer(r) || clavier);
        let vu = style::ouvre(ctx, id_etat().with("commandes"), montrees);
        // La pause prend la place du texte « audio uniquement » ; ce qui charge ou a échoué garde le sien.
        let pause = joue && erreur.is_none();
        let attente = attente.filter(|_| !pause || vu == 0.0);
        self.attente_ui(ui, ctx, video, coins, attente.map(|t| (t, !joue)));
        if let Some(m) = &erreur {
            let p = ui.painter();
            p.rect_filled(video, coins, style::voile(style::VOILE_TEXTE));
            let l = video.width() - 2.0 * style::E16;
            let g = c::mise_en_page(p, m, Texte::Corps, style::BLANC, l, 3);
            let g = c::au_milieu(p, &g);
            let haut = video.center() - vec2(0.0, g.size().y / 2.0);
            p.galley(haut, g, style::BLANC);
        }
        if pause && vu > 0.0 {
            // Sous les boutons du haut et du milieu, puis il se fond dans l'image.
            let y = video.center().y + style::ICONE / 2.0;
            let (haut, bas) = video.split_top_bottom_at_y(y);
            let voile = |force: f32| style::voile(force * vu);
            let milieu = voile(style::VOILE_BOUTONS);
            let p = ui.painter();
            c::degrade(p, haut, voile(style::VOILE_BORD), milieu, false);
            c::degrade(p, bas, milieu, voile(0.0), false);
        }
        c::arrondir(ui.painter(), video, style::R_LIGNE, fond);
        c::anneau(ui, rep, r, style::R_LISTE, false);

        // Avec Tab : agrandir, pause, fermer, puis le son. Sa place est toujours prise : sinon le bouton du son changerait
        // d'identité quand elles arrivent, et perdrait le focus.
        let mut tiree = false;
        ui.scope(|ui| {
            if vu > 0.0 {
                ui.set_opacity(vu);
                tiree |= self.sur_la_video_ui(ui, ctx, video, pause);
            }
        });
        tiree |= self.pied_ui(ui, ctx, r, &login, &titre, &jeu, erreur.is_some());
        self.bords_ui(ui, ctx, r, e);
        if (rep.drag_started() || tiree) && matches!(e.geste, Geste::Repos) {
            if let Some(p) = ctx.input(|i| i.pointer.press_origin()) {
                e.geste = Geste::Portee(p - r.min);
            }
        }
        if rep.clicked() {
            self.restore_watch(ctx);
        }
    }

    /// Photo, titre, chaîne et jeu ; le son, toujours là. `true` : on tire la carte par un de ces boutons.
    #[allow(clippy::too_many_arguments)]
    fn pied_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        r: Rect,
        login: &str,
        titre: &str,
        jeu: &str,
        en_erreur: bool,
    ) -> bool {
        let pied = Rect::from_min_max(
            pos2(r.left() + style::E12, r.bottom() - PIED),
            pos2(r.right() - style::E8, r.bottom()),
        );
        let mut tiree = false;
        let boutons = c::rangee(ui, pied, true, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let coupe = self.son_coupe();
            let nom = if coupe {
                tr("Réactiver le son")
            } else {
                tr("Couper le son")
            };
            let b = c::bouton_du_son(ui, Role::Nu, coupe, nom);
            tiree |= b.drag_started();
            if b.clicked() {
                self.toggle_mute();
            }
            if en_erreur {
                let nom = tr("Réessayer");
                let b = c::bouton_rond(ui, Role::Nu, Icone::Actualiser, false, nom);
                tiree |= b.drag_started();
                if b.clicked() {
                    self.reessayer(ctx);
                }
            }
        });
        let photo = Rect::from_center_size(
            pos2(pied.left() + style::PHOTO_CARTE / 2.0, pied.center().y),
            Vec2::splat(style::PHOTO_CARTE),
        );
        let p = ui.painter();
        c::photo(p, photo, self.avatars.get(login), login);
        let x = photo.right() + style::E12;
        let place = boutons.left() - style::E8 - x;
        let jeu = if place >= AVEC_JEU { jeu } else { "" };
        c::deux_lignes(p, pos2(x, pied.center().y), titre, [login, jeu], place);
        tiree
    }

    /// Sur l'image : agrandir à gauche (et la taille d'origine si elle a changé), fermer à droite, pause au milieu. `true` : on tire la
    /// carte par un de ces boutons.
    fn sur_la_video_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        video: Rect,
        pause: bool,
    ) -> bool {
        let role = Role::ImageVoilee;
        let haut = Rect::from_min_size(
            video.min + Vec2::splat(style::E8),
            vec2(video.width() - 2.0 * style::E8, style::H_PRINCIPAL),
        );
        let s = &self.settings;
        let d_origine = s.mini_pos == [1.0, 1.0] && (s.mini_width - LARGEUR).abs() < 0.5;
        let mut tiree = false;
        c::rangee(ui, haut, false, |ui| {
            let b = c::bouton_rond(ui, role, Icone::Agrandir, false, tr("Agrandir"));
            tiree |= b.drag_started();
            if b.clicked() {
                self.restore_watch(ctx);
            }
            if d_origine {
                return;
            }
            let nom = tr("Taille et place d'origine");
            let b = c::bouton_rond(ui, role, Icone::Annuler, false, nom);
            tiree |= b.drag_started();
            if b.clicked() {
                self.settings.mini_pos = [1.0, 1.0];
                self.settings.mini_width = LARGEUR;
            }
        });
        if pause {
            let milieu = Rect::from_center_size(video.center(), Vec2::splat(style::H_PRINCIPAL));
            c::rangee(ui, milieu, false, |ui| {
                let (icone, nom) = if self.paused {
                    (Icone::Lecture, tr("Lecture"))
                } else {
                    (Icone::Pause, tr("Pause"))
                };
                let b = c::bouton_rond(ui, role, icone, true, nom);
                tiree |= b.drag_started();
                if b.clicked() {
                    self.toggle_pause();
                }
            });
        }
        c::rangee(ui, haut, true, |ui| {
            let b = c::bouton_rond(ui, role, Icone::Fermer, false, tr("Fermer"));
            tiree |= b.drag_started();
            if b.clicked() {
                self.stop_watch(ctx);
            }
        });
        tiree
    }

    /// Les deux bords et le coin tournés vers le milieu de la page se tirent ; le coin opposé ne bouge pas.
    fn bords_ui(&self, ui: &Ui, ctx: &egui::Context, r: Rect, e: &mut Etat) {
        let a_gauche = r.center().x > e.zone.center().x;
        let en_haut = r.center().y > e.zone.center().y;
        let (x, fixe_x) = if a_gauche {
            (r.left(), r.right())
        } else {
            (r.right(), r.left())
        };
        let (y, fixe_y) = if en_haut {
            (r.top(), r.bottom())
        } else {
            (r.bottom(), r.top())
        };
        let bords = [
            (Sens::Cote, pos2(x, r.center().y), vec2(PRISE, r.height())),
            (Sens::Hauteur, pos2(r.center().x, y), vec2(r.width(), PRISE)),
            (Sens::Coin, pos2(x, y), Vec2::splat(2.0 * PRISE)),
        ];
        for (sens, centre, taille) in bords {
            let bord = Rect::from_center_size(centre, taille);
            let rep = ui.interact(bord, id_etat().with(sens as u8), Sense::DRAG);
            if rep.drag_started() {
                if let Some(p) = ctx.input(|i| i.pointer.press_origin()) {
                    e.geste = Geste::Tiree(Tirage {
                        sens,
                        prise: p - centre,
                        fixe: pos2(fixe_x, fixe_y),
                        a_gauche,
                        en_haut,
                    });
                }
            }
            if !(rep.hovered() || rep.dragged()) {
                continue;
            }
            ctx.set_cursor_icon(match sens {
                Sens::Cote => egui::CursorIcon::ResizeHorizontal,
                Sens::Hauteur => egui::CursorIcon::ResizeVertical,
                Sens::Coin if a_gauche == en_haut => egui::CursorIcon::ResizeNwSe,
                Sens::Coin => egui::CursorIcon::ResizeNeSw,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone() -> Rect {
        Rect::from_min_size(pos2(216.0, 44.0), vec2(984.0, 665.0))
    }

    /// Où qu'on la lâche, la carte finit entière dans la page, contre un bord ; tout près d'un coin, dans ce coin.
    #[test]
    fn toujours_contre_un_bord() {
        let (z, t) = (zone(), taille(LARGEUR));
        for x in 0..20 {
            for y in 0..14 {
                let coin = z.min + vec2(x as f32 * 50.0, y as f32 * 48.0);
                let [fx, fy] = collee(z, coin, t);
                assert!([fx, fy].iter().any(|f| *f == 0.0 || *f == 1.0));
                let carte = carte_a(z, [fx, fy], t);
                assert!(z.shrink(AUTOUR - 0.1).contains_rect(carte), "{carte:?}");
            }
        }
        let c = course(z, t);
        assert_eq!(collee(z, c.min + vec2(20.0, 10.0), t), [0.0, 0.0]);
        assert_eq!(collee(z, c.max - vec2(5.0, 30.0), t), [1.0, 1.0]);
    }

    /// Valeurs illisibles des réglages, et page trop petite : la carte reste dans la page.
    #[test]
    fn cas_limites() {
        let petite = Rect::from_min_size(pos2(60.0, 44.0), vec2(611.0, 338.0));
        for z in [zone(), petite] {
            let (min, max) = largeurs(z);
            assert!(min <= max);
            let carte = carte_a(z, [f32::NAN, 7.0], taille(min));
            assert!(z.contains_rect(carte), "{carte:?} dans {z:?}");
        }
    }

    /// Tirer un bord : le coin opposé ne bouge pas, et la taille suit la souris.
    #[test]
    fn tirer_un_bord() {
        let carte = carte_a(zone(), [1.0, 1.0], taille(LARGEUR));
        for (sens, d) in [
            (Sens::Cote, vec2(-80.0, 0.0)),
            (Sens::Hauteur, vec2(0.0, -45.0)),
            (Sens::Coin, vec2(-80.0, -10.0)),
        ] {
            let t = Tirage {
                sens,
                prise: Vec2::ZERO,
                fixe: carte.max,
                a_gauche: true,
                en_haut: true,
            };
            let l = t.largeur(carte.min + d);
            assert!((l - 400.0).abs() < 1.0, "{sens:?} : {l}");
            assert_eq!(t.carte(taille(l)).max, carte.max);
        }
    }
}
