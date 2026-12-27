//! Messages du chat : seuls ceux qu'on voit sont dessinés, le chat s'arrête sous le pointeur et revient en bas ensuite.
use super::{attente, c, id_champ, Action, Options};
use crate::app::interface::icones::Icone;
use crate::app::interface::style::{self, Texte};
use crate::chat::client::AuthState;
use crate::chat::emotes::{Distance, Emotes, Vue};
use crate::chat::parse::{ChatMessage, Segment};
use crate::chat::saisie::{de_confiance, domaine, Reponse};
use crate::chat::ChatState;
use crate::couleurs;
use crate::i18n::tr;
use eframe::egui::{self, vec2, Color32, Rect, Response, Sense, Ui, Vec2};

const EMOTE: f32 = 24.0;
const BADGE: f32 = 18.0;
/// Espace entre deux mots, et entre un pseudo et son message.
const MOT: f32 = style::E4;
/// Contraste d'un pseudo sur son fond.
const LISIBLE: f32 = 4.6;
/// À moins de tant de points du bas, on y est.
const PRES_DU_BAS: f32 = 8.0;
/// Rythme des emotes animées.
pub(super) const IMAGE_SUIVANTE: std::time::Duration = std::time::Duration::from_millis(40);

fn id_retour() -> egui::Id {
    egui::Id::unique("chat_jump_button")
}

/// Où est le bouton « Revenir en bas ».
fn place_du_retour(vue: Rect) -> Rect {
    Rect::from_center_size(
        vue.center_bottom() - vec2(0.0, style::H_BOUTON / 2.0 + style::E8),
        Vec2::splat(style::H_BOUTON),
    )
}

fn id_lien() -> egui::Id {
    egui::Id::unique("chat-lien-a-confirmer")
}

/// Ce qu'un message demande.
#[derive(Default)]
struct Demande {
    repondre: bool,
    action: Option<Action>,
}

/// Message épinglé, en haut du chat.
pub(super) struct Dessus {
    /// Hauteur prise au-dessus des messages.
    pub(super) pris: f32,
    /// Ce qu'il couvre, déplié par-dessus les messages.
    pub(super) couvert: Option<Rect>,
}

pub(super) fn liste(
    ui: &mut Ui,
    chat: &ChatState,
    emotes: &mut Emotes,
    en_bas: &mut bool,
    reponse: &mut Option<Reponse>,
    dessus: Dessus,
    o: &Options,
) -> Option<Action> {
    confirmer_lien(ui.ctx());
    let mut action = None;
    // Appui sur « Revenir en bas » : le bouton est posé sur les derniers messages.
    let appui = ui
        .ctx()
        .read_response(id_retour())
        .is_some_and(|r| r.is_pointer_button_down_on());
    // Pointeur sur les messages : le chat ne défile plus, on peut lire, et cliquer sur ce qu'on vise.
    let zone = ui.available_rect_before_wrap();
    // Un menu ou une fenêtre posés dessus ne comptent pas.
    let sur_l_epingle = dessus.couvert.is_some_and(|r| ui.rect_contains_pointer(r));
    let survol = ui.rect_contains_pointer(zone) && !sur_l_epingle;
    // On vient de cliquer sur « Revenir en bas » : la souris restée là où il était ne met pas le chat en pause.
    let cle_suivi = egui::Id::unique("chat_suivi_apres_retour");
    let suivi = ui.data(|d| d.get_temp(cle_suivi)).unwrap_or(false);
    let sur_le_retour = suivi && ui.rect_contains_pointer(place_du_retour(zone));
    if suivi && !sur_le_retour {
        ui.data_mut(|d| d.remove::<bool>(cle_suivi));
    }
    let survol = survol && !sur_le_retour;
    let cle_pause = egui::Id::unique("chat_pause_survol");
    let (en_pause, reprendre) = ui
        .data(|d| d.get_temp::<(bool, bool)>(cle_pause))
        .unwrap_or((false, false));
    if en_pause && !survol && reprendre {
        *en_bas = true;
    }
    // Un autre chat s'ouvre (chaîne, multistream, VOD) : en bas, où qu'on ait été dans celui d'avant.
    let cle_chat = egui::Id::unique("chat_affiche");
    if ui.data(|d| d.get_temp::<u64>(cle_chat)) != Some(chat.numero) {
        ui.data_mut(|d| {
            d.insert_temp(cle_chat, chat.numero);
            d.remove::<(bool, bool)>(cle_pause);
        });
        *en_bas = true;
    }
    let saut = std::mem::take(en_bas);
    // Le message épinglé prend ou rend sa place : les messages restent où ils sont à l'écran, dès cette image.
    let cle_haut = egui::Id::unique("chat_sous_l_epingle").with(chat.numero);
    let (pris, defile, au_bout) = ui
        .data(|d| d.get_temp::<(f32, f32, bool)>(cle_haut))
        .unwrap_or((dessus.pris, 0.0, false));
    let decale = dessus.pris - pris;
    let mut zone_qui_defile = egui::ScrollArea::vertical();
    if decale != 0.0 {
        zone_qui_defile = zone_qui_defile.vertical_scroll_offset((defile + decale).max(0.0));
        *en_bas |= au_bout && !survol;
    }
    let sortie = zone_qui_defile
        .id_salt("messages")
        .stick_to_bottom(!survol)
        .scroll_source(egui::scroll_area::ScrollSource {
            mouse_wheel: !sur_l_epingle,
            ..Default::default()
        })
        .auto_shrink([false, false])
        .animated(!saut)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let peut_repondre =
                matches!(chat.auth, AuthState::Authenticated(_)) && !o.reserve && !o.lecture_seule;
            defiler(ui, chat, emotes, o, peut_repondre, saut, |m, d| {
                if d.repondre {
                    *reponse = Some(Reponse {
                        id: m.id.clone(),
                        user: m.user.clone(),
                    });
                    return true;
                }
                if d.action.is_some() {
                    action = d.action;
                }
                false
            });
            if saut {
                ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
            } else if appui {
                // Le texte sous le bouton commence aussi une sélection, qui ferait défiler le chat : sa cible est
                // remplacée par ce qu'on voit déjà.
                ui.scroll_to_rect(ui.clip_rect(), None);
            }
        });
    let vue = sortie.inner_rect;
    let occupe = if chat.messages.is_empty() {
        0.0
    } else {
        sortie.content_size.y
    };
    attente::dessiner(ui, chat, o, vue, vue.top() - dessus.pris, occupe);
    if o.fondu && sortie.state.clamped_offset().y > 0.0 {
        c::fondre_les_bords(ui.painter(), vue, [true, false], o.fond);
    }
    let bas = sortie.state.clamped_offset().y + vue.height() >= sortie.content_size.y - PRES_DU_BAS;
    let ou = (dessus.pris, sortie.state.clamped_offset().y, bas);
    ui.data_mut(|d| d.insert_temp(cle_haut, ou));
    // Molette pendant la pause : on a choisi où lire, plus de retour automatique.
    let molette = ui.input(|i| {
        i.smooth_scroll_delta.y != 0.0
            || i.events
                .iter()
                .any(|e| matches!(e, egui::Event::MouseWheel { .. }))
    });
    // Il repartira quand la souris s'en ira, s'il était en bas quand elle est entrée, ou s'il y est revenu. Gardé à chaque image : un message
    // peut arriver au moment même où elle entre.
    let reprendre = if survol {
        bas || (reprendre && !molette)
    } else {
        bas || saut
    };
    ui.data_mut(|d| d.insert_temp(cle_pause, (survol, reprendre)));
    if !bas && revenir_en_bas(ui, vue) {
        *en_bas = true;
        ui.data_mut(|d| {
            d.insert_temp(cle_suivi, true);
            d.insert_temp(cle_pause, (false, true));
        });
        ui.ctx().request_repaint();
    }
    action
}

/// Bouton rond posé sur les derniers messages, partout où le chat s'affiche.
fn revenir_en_bas(ui: &mut Ui, vue: Rect) -> bool {
    let t = tr("Revenir en bas");
    let r = place_du_retour(vue);
    let role = c::Role::Flottant;
    c::bouton_rond_ici(ui, r, id_retour(), role, Icone::FlecheBas, t).clicked()
}

/// Les messages, de haut en bas. `recevoir` : ce qu'un message demande ; vrai si l'utilisateur veut répondre.
fn defiler(
    ui: &mut Ui,
    chat: &ChatState,
    emotes: &mut Emotes,
    o: &Options,
    peut_repondre: bool,
    saut: bool,
    mut recevoir: impl FnMut(&ChatMessage, Demande) -> bool,
) {
    let heure = ui.input(|i| i.time);
    let ctx = ui.ctx().clone();
    // Tout est dessiné, même hors de la vue, quand un message caché compte aussi : sélection de texte, lecteur d'écran,
    // Tab et flèches (egui cherche l'élément suivant dans toute la page).
    let selection = ctx
        .plugin::<egui::text_selection::LabelSelectionState>()
        .lock()
        .has_selection();
    let lecteur_d_ecran = ctx.accesskit_node_builder(ui.unique_id(), |_| ()).is_some();
    let touche = ui.input(|i| {
        use egui::Key::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Tab};
        [Tab, ArrowUp, ArrowDown, ArrowLeft, ArrowRight]
            .into_iter()
            .any(|k| i.key_pressed(k))
    });
    // Le clavier est dans un message, peut-être caché. Ailleurs (champ de recherche ouvert par-dessus), le chat n'y change rien.
    let autre_focus = ui
        .memory(|m| m.focused())
        .filter(|f| *f != id_champ())
        .is_some_and(|f| {
            ctx.read_response(f).is_none_or(|r| {
                r.layer_id == ui.layer_id() && ui.max_rect().x_range().contains(r.rect.center().x)
            })
        });
    let passe = ctx.cumulative_pass_nr();
    PLACES.with_borrow_mut(|places| {
        if touche {
            places.touche = Some(passe);
        }
        let complet = selection
            || lecteur_d_ecran
            || autre_focus
            || places.touche.is_some_and(|t| passe <= t + 1);
        places.valider(ui, chat, emotes, o);
        let premier = chat.recus.saturating_sub(chat.messages.len() as u64);
        // Une hauteur de chat au-dessus et au-dessous : les emotes libérées y reviennent avant d'être vues.
        let vue = ui.clip_rect();
        let autour = vue.expand2(vec2(0.0, vue.height()));
        for (n, m) in (premier..).zip(&chat.messages) {
            let coin = ui.available_rect_before_wrap().min.to_vec2();
            let place = places.places.get(&n).map(|p| p.translate(coin));
            let distance = match place {
                None => Distance::Inconnue,
                Some(r) if autour.intersects(r) => Distance::Proche,
                Some(_) => Distance::Loin,
            };
            emotes.a_distance(distance);
            if let Some(r) = place.filter(|_| !complet) {
                if !ui.is_rect_visible(r) {
                    // Hors de la vue : sa place. Tout près, ses emotes restent en mémoire ; plus loin, elles peuvent être libérées.
                    if distance == Distance::Proche {
                        toucher_emotes(m, emotes, o, heure);
                    }
                    ui.skip_ahead_auto_ids(1);
                    ui.allocate_rect(r, Sense::hover());
                    continue;
                }
            }
            let mut d = Demande::default();
            let r = message(ui, m, emotes, o, peut_repondre, &mut d);
            if place.is_none() && autour.intersects(r) {
                emotes.a_distance(Distance::Proche);
                toucher_emotes(m, emotes, o, heure);
            }
            if !saut {
                places.places.insert(n, r.translate(-coin));
            }
            if recevoir(m, d) {
                ui.memory_mut(|mem| mem.request_focus(id_champ()));
            }
        }
        emotes.a_distance(Distance::Proche);
    });
}

/// Un message ; rend la place prise.
fn message(
    ui: &mut Ui,
    m: &ChatMessage,
    emotes: &mut Emotes,
    o: &Options,
    peut_repondre: bool,
    d: &mut Demande,
) -> Rect {
    let pal = style::palette();
    // Ligne de l'application (message refusé…) : discrète, sans pseudo.
    if m.systeme {
        let t: String = m.segments.iter().map(texte_du_segment).collect();
        let cadre = egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(style::E16 as i8, style::E4 as i8));
        return cadre
            .show(ui, |ui| {
                let job = c::morceau(&t, Texte::Second, o.echelle, pal.discret);
                ui.add(egui::Label::new(job).wrap());
            })
            .response
            .rect;
    }
    // Une réponse qui m'est faite me mentionne ; celles entre les autres restent des messages comme les autres.
    let en_avant = m.annonce.is_some() || m.is_mention || m.highlight;
    let fond = if m.supprime {
        style::retire(o.fond)
    } else if en_avant {
        o.fond.blend(style::survol(1.0))
    } else {
        o.fond
    };
    // Mis en avant : un fond arrondi qui déborde de 8 ; le texte reste aligné sur les autres messages.
    let cadre = if en_avant || m.supprime {
        egui::Frame::NONE
            .fill(fond)
            .corner_radius(style::R_LIGNE)
            .inner_margin(style::E8)
            .outer_margin(egui::Margin::symmetric(style::E8 as i8, style::E4 as i8))
    } else {
        egui::Frame::NONE.inner_margin(egui::Margin::symmetric(style::E16 as i8, style::E4 as i8))
    };
    let rendu = cadre.show(ui, |ui| {
        ui.set_width(ui.available_width());
        // Les seuls textes de l'appli qu'on peut sélectionner et copier.
        ui.style_mut().interaction.selectable_labels = true;
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        if let Some(a) = &m.annonce {
            let t = crate::twitch::strip_emoji(a);
            let job = c::morceau(&t, Texte::Fort, o.echelle, pal.texte);
            ui.add(egui::Label::new(job).wrap());
            if m.segments.is_empty() {
                return;
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(MOT, 0.0);
            ui.spacing_mut().interact_size.y = Texte::Corps.interligne() * o.echelle;
            phrase(ui, m, emotes, o, peut_repondre, fond, d);
        });
        if m.supprime {
            let t = tr("Message supprimé par la modération");
            let job = c::morceau(t, Texte::Second, o.echelle, pal.discret);
            ui.add(egui::Label::new(job).wrap());
        }
    });
    rendu.response.rect
}

/// Heure, badges, pseudo, puis le texte avec ses emotes et ses liens.
fn phrase(
    ui: &mut Ui,
    m: &ChatMessage,
    emotes: &mut Emotes,
    o: &Options,
    peut_repondre: bool,
    fond: Color32,
    d: &mut Demande,
) {
    let pal = style::palette();
    let mot = |t: &str, niveau, couleur| c::morceau(t, niveau, o.echelle, couleur);
    if o.heures && !m.time.is_empty() {
        ui.label_simple(mot(&m.time, Texte::Second, pal.discret));
    }
    let heure = ui.input(|i| i.time);
    if let Some(x) = &o.badges {
        for b in &m.badges {
            let cote = BADGE * o.echelle;
            match x.badges.get(b).map(|cle| emotes.voir(cle, heure)) {
                Some(Vue::Image(t, anime)) => drop(image(ui, t, anime, cote)),
                Some(Vue::Place) => drop(place_vide(ui, cote)),
                Some(Vue::Texte) | None => {}
            }
        }
    }
    let couleur = m.color.map_or_else(
        || couleurs::couleur_du_pseudo(&m.user),
        couleurs::depuis_twitch,
    );
    let couleur = couleurs::readable_on(couleur, fond, LISIBLE);
    let nom = egui::Label::new(mot(&m.user, Texte::Fort, couleur));
    let repondable = peut_repondre && !m.id.is_empty();
    let r = if repondable {
        ui.add(nom.sense(Sense::click_and_drag()).selectable(false))
    } else {
        ui.add(nom)
    };
    menu_du_pseudo(&r, m, repondable, d);
    if repondable && c::aide(r, tr("Répondre")).clicked() {
        d.repondre = true;
    }
    let encre = if m.refuse {
        pal.discret
    } else if m.is_action {
        couleur
    } else {
        pal.texte
    };
    for s in &m.segments {
        match s {
            Segment::Text(t) => {
                let t = crate::twitch::strip_emoji(t);
                if t.trim().is_empty() {
                    continue;
                }
                let mut job = mot(t.trim(), Texte::Corps, encre);
                for s in &mut job.sections {
                    s.format.italics = m.is_action;
                    if m.refuse {
                        s.format.strikethrough = egui::Stroke::new(style::TRAIT, encre);
                    }
                }
                ui.label_simple(job);
            }
            Segment::Emote { id, name } => match emotes.voir(id, heure) {
                Vue::Image(t, anime) => {
                    let r = image(ui, t, anime, EMOTE * o.echelle);
                    c::aide(r, name);
                }
                Vue::Place => {
                    c::aide(place_vide(ui, EMOTE * o.echelle), name);
                }
                Vue::Texte => {
                    ui.label_simple(mot(name, Texte::Corps, encre));
                }
            },
            Segment::Link(url) => lien(ui, url, mot(url, Texte::Corps, encre)),
        }
    }
}

/// Raccourci : un texte qui passe à la ligne avec ce qui l'entoure.
trait TexteSimple {
    fn label_simple(&mut self, job: egui::text::LayoutJob) -> Response;
}

impl TexteSimple for Ui {
    fn label_simple(&mut self, job: egui::text::LayoutJob) -> Response {
        self.add(egui::Label::new(job))
    }
}

/// Emote ou badge ; animé et visible, il redemande l'image suivante.
fn image(ui: &mut Ui, t: egui::TextureId, anime: bool, cote: f32) -> Response {
    let r = ui.add(egui::Image::new((t, Vec2::splat(cote))));
    if anime && ui.is_rect_visible(r.rect) {
        ui.ctx().request_repaint_after(IMAGE_SUIVANTE);
    }
    r
}

/// Place d'une image qui revient du disque.
fn place_vide(ui: &mut Ui, cote: f32) -> Response {
    let (_, r) = ui.allocate_exact_size(Vec2::splat(cote), Sense::hover());
    r
}

/// Lien : souligné. Hors de Twitch, un clic montre d'abord le vrai domaine.
fn lien(ui: &mut Ui, url: &str, mut job: egui::text::LayoutJob) {
    for s in &mut job.sections {
        s.format.underline = egui::Stroke::new(style::TRAIT, s.format.color);
    }
    let r = ui.add(egui::Label::new(job).sense(Sense::click_and_drag()));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, url));
    if r.clicked() {
        suivre_le_lien(ui, url);
    }
}

pub(super) fn suivre_le_lien(ui: &Ui, url: &str) {
    if de_confiance(&domaine(url).unwrap_or_default()) {
        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
    } else {
        ui.data_mut(|d| d.insert_temp(id_lien(), url.to_owned()));
    }
}

fn confirmer_lien(ctx: &egui::Context) {
    let Some(url) = ctx.data(|d| d.get_temp::<String>(id_lien())) else {
        return;
    };
    let dom = domaine(&url).unwrap_or_default();
    let phrases = [
        (Texte::Corps, tr("Ce lien mène hors de Twitch, vers :")),
        (Texte::Fort, dom.as_str()),
        (Texte::Second, url.as_str()),
    ];
    let titre = tr("Ouvrir ce lien ?");
    let id = id_lien().with("fenetre");
    if let Some(ouvrir) = c::dialogue(ctx, id, titre, &phrases, tr("Ouvrir")) {
        if ouvrir {
            ctx.open_url(egui::OpenUrl::new_tab(&url));
        }
        ctx.data_mut(|d| d.remove::<String>(id_lien()));
    }
}

/// Clic droit sur un pseudo.
fn menu_du_pseudo(r: &Response, m: &ChatMessage, repondable: bool, d: &mut Demande) {
    if m.login.is_empty() {
        return;
    }
    let lignes = [
        tr("Répondre"),
        tr("Ouvrir sa chaîne"),
        tr("Copier le pseudo"),
        tr("Ignorer ce pseudo"),
    ];
    c::menu_clic_droit(r, &lignes, false, |ui| {
        c::titre_de_groupe(ui, &m.user);
        let mut ligne = |icone, t| -> bool { c::ligne_menu(ui, Some(icone), t, None).clicked() };
        if repondable && ligne(Icone::Repondre, lignes[0]) {
            d.repondre = true;
        }
        if ligne(Icone::TvLecture, lignes[1]) {
            d.action = Some(Action::OuvrirChaine(m.login.clone()));
        }
        let copier = ligne(Icone::Copier, lignes[2]);
        if ligne(Icone::Ignorer, lignes[3]) {
            d.action = Some(Action::Ignorer(m.login.clone()));
        }
        if copier {
            ui.ctx().copy_text(m.user.clone());
        }
        if copier || d.repondre || d.action.is_some() {
            ui.close();
        }
    });
}

pub(super) fn texte_du_segment(s: &Segment) -> &str {
    match s {
        Segment::Text(t) | Segment::Link(t) => t,
        Segment::Emote { name, .. } => name,
    }
}

/// Le message montre une de ces emotes, ou un de ces badges.
fn montre(m: &ChatMessage, ids: &std::collections::HashSet<String>, o: &Options) -> bool {
    let mut badges = o
        .badges
        .iter()
        .flat_map(|x| m.badges.iter().filter_map(|b| x.badges.get(b)));
    badges.any(|cle| ids.contains(cle))
        || m.segments
            .iter()
            .any(|s| matches!(s, Segment::Emote { id, .. } if ids.contains(id)))
}

/// Ce que le dessin d'un message demande aux emotes, sans le dessiner.
fn toucher_emotes(m: &ChatMessage, emotes: &mut Emotes, o: &Options, heure: f64) {
    if let Some(x) = &o.badges {
        for cle in m.badges.iter().filter_map(|b| x.badges.get(b)) {
            emotes.get(cle, heure);
        }
    }
    for s in &m.segments {
        if let Segment::Emote { id, .. } = s {
            emotes.get(id, heure);
        }
    }
}

/// Place de chaque message à son dernier dessin, par rapport à l'endroit où il commençait : hors de la vue, elle est
/// réservée sans rien refaire. Un chat de 500 messages reste ainsi aussi léger qu'un chat de 20.
#[derive(Default)]
struct Places {
    cle: Option<Cle>,
    largeur: f32,
    places: std::collections::HashMap<u64, Rect>,
    /// Dernière passe où Tab ou une flèche a été pressée.
    touche: Option<u64>,
    /// La largeur a changé : heure à laquelle les places des messages cachés, d'une autre largeur, seront refaites.
    a_refaire: Option<f64>,
}

/// Tant que la largeur change (chat tiré à la souris), seuls les messages visibles sont remis en page : tous les refaire à chaque image
/// prenait 14 ms pour 400 messages (mesuré le 25/12/2026).
const LARGEUR_FIXEE: f64 = 0.1;

/// Ce dont dépend la taille des messages, en plus de leur texte.
#[derive(PartialEq)]
struct Cle {
    chat: u64,
    pixels_par_point: u32,
    echelle: u32,
    heures: bool,
    badges: Option<usize>,
    polices: Vec<String>,
}

thread_local! {
    static PLACES: std::cell::RefCell<Places> = std::cell::RefCell::new(Places::default());
}

impl Places {
    fn valider(&mut self, ui: &Ui, chat: &ChatState, emotes: &mut Emotes, o: &Options) {
        let changees = emotes.changees();
        let cle = Cle {
            chat: chat.numero,
            pixels_par_point: ui.ctx().pixels_per_point().to_bits(),
            echelle: o.echelle.to_bits(),
            heures: o.heures,
            badges: o
                .badges
                .as_ref()
                .map(|b| std::sync::Arc::as_ptr(b) as usize),
            polices: ui
                .ctx()
                .fonts(|f| f.definitions().font_data.keys().cloned().collect()),
        };
        let heure = ui.input(|i| i.time);
        let largeur = ui.available_width();
        if std::mem::replace(&mut self.largeur, largeur) != largeur {
            self.a_refaire = Some(heure + LARGEUR_FIXEE);
        }
        let refaire = self.a_refaire.is_some_and(|t| heure >= t);
        if self.cle.as_ref() != Some(&cle) || refaire {
            self.places.clear();
            self.cle = Some(cle);
            self.a_refaire = None;
        } else if !changees.is_empty() {
            // Seuls les messages qui montrent une de ces emotes : tout refaire à chaque arrivée figeait l'image.
            let premier = chat.recus.saturating_sub(chat.messages.len() as u64);
            for (n, m) in (premier..).zip(&chat.messages) {
                if montre(m, &changees, o) {
                    self.places.remove(&n);
                }
            }
        }
        if let Some(t) = self.a_refaire {
            let reste = std::time::Duration::from_secs_f64((t - heure).max(0.0));
            ui.ctx().request_repaint_after(reste);
        }
        if self.places.len() > chat.messages.len() {
            let premier = chat.recus.saturating_sub(chat.messages.len() as u64);
            self.places.retain(|n, _| *n >= premier);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{chat as dessiner, Saisie};
    use super::*;
    use crate::chat::client::ConnState;

    fn options() -> Options {
        Options {
            connexion: false,
            echelle: 1.0,
            heures: false,
            badges: None,
            extras: None,
            reserve: false,
            lecture_seule: false,
            code: None,
            avis: None,
            fond: style::palette().cote,
            fondu: true,
        }
    }

    fn un(i: usize) -> ChatMessage {
        ChatMessage {
            user: format!("u{i}"),
            login: format!("u{i}"),
            segments: vec![Segment::Text(format!("message numéro {i}"))],
            ..Default::default()
        }
    }

    /// Un chat de 300 × 400, dessiné image par image.
    struct Banc {
        ctx: egui::Context,
        chat: ChatState,
        emotes: Emotes,
        texte: String,
        en_bas: bool,
        t: f64,
        largeur: f32,
    }

    impl Banc {
        fn new(n: usize) -> Self {
            let ctx = egui::Context::default();
            let mut f = egui::FontDefinitions::default();
            style::ajouter_polices(&mut f);
            ctx.set_fonts(f);
            let mut chat = ChatState::new();
            chat.conn = ConnState::Connected;
            for i in 0..n {
                chat.push(un(i));
            }
            Self {
                emotes: Emotes::hors_ligne(&ctx, &[]),
                ctx,
                chat,
                texte: String::new(),
                en_bas: false,
                t: 0.0,
                largeur: 300.0,
            }
        }

        fn image(&mut self, events: Vec<egui::Event>) -> Option<Action> {
            self.t += 1.0 / 60.0;
            let ecran = Rect::from_min_size(egui::Pos2::ZERO, vec2(self.largeur, 400.0));
            let entree = egui::RawInput {
                screen_rect: Some(ecran),
                time: Some(self.t),
                events,
                ..Default::default()
            };
            let mut action = None;
            let mut rep = None;
            let mut sortie = self.ctx.run_ui(entree, |ui| {
                let saisie = Saisie {
                    texte: &mut self.texte,
                    reponse: &mut rep,
                    en_bas: &mut self.en_bas,
                };
                action = dessiner(ui, &self.chat, &mut self.emotes, saisie, &options());
            });
            sortie.textures_delta.clear();
            action
        }

        fn images(&mut self, n: usize, e: egui::Event) {
            for _ in 0..n {
                self.image(vec![e.clone()]);
            }
        }

        fn retour_propose(&self) -> bool {
            self.ctx.read_response(id_retour()).is_some()
        }
    }

    fn dessus() -> egui::Event {
        egui::Event::PointerMoved(egui::pos2(150.0, 150.0))
    }

    #[test]
    fn pause_sous_le_pointeur() {
        let mut b = Banc::new(80);
        b.images(5, egui::Event::PointerGone);
        assert!(!b.retour_propose(), "en bas au départ");
        b.images(1, dessus());
        for i in 80..100 {
            b.chat.push(un(i));
        }
        b.images(5, dessus());
        assert!(b.retour_propose(), "les nouveaux messages arrivent dessous");
        b.images(5, egui::Event::PointerGone);
        assert!(!b.retour_propose(), "pointeur parti : retour en bas");
    }

    #[test]
    fn molette_garde_la_lecture() {
        let mut b = Banc::new(80);
        b.images(5, egui::Event::PointerGone);
        b.images(1, dessus());
        b.image(vec![
            dessus(),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, 600.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            },
        ]);
        b.images(20, dessus());
        b.images(5, egui::Event::PointerGone);
        assert!(b.retour_propose(), "remonté à la molette : on y reste");
        // Un autre chat, déjà rempli : il s'ouvre en bas et suit, même sous la souris. Le premier aussi quand on y revient.
        let mut autre = Banc::new(80).chat;
        for (souris, dernier) in [(egui::Event::PointerGone, 80), (dessus(), 81)] {
            std::mem::swap(&mut b.chat, &mut autre);
            b.images(3, souris);
            assert!(!b.retour_propose(), "ouvert en bas");
            b.images(1, egui::Event::PointerGone);
            b.chat.push(un(dernier));
            b.images(5, egui::Event::PointerGone);
            assert!(!b.retour_propose(), "il suit");
        }
    }

    fn touche(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Tab complète et passe à la proposition suivante ; Entrée envoie, vide le champ et garde la main.
    #[test]
    fn saisie_au_clavier() {
        let mut b = Banc::new(1);
        b.chat.auth = AuthState::Authenticated("moi".into());
        for (n, i) in [("Kappa", "25"), ("KappaPride", "55338")] {
            b.chat.emotes_vues.insert(n.into(), i.into());
        }
        b.texte = "gg ka".into();
        b.image(vec![]);
        b.ctx.memory_mut(|m| m.request_focus(id_champ()));
        b.image(vec![]);
        for attendu in ["gg Kappa ", "gg KappaPride ", "gg Kappa "] {
            b.image(vec![touche(egui::Key::Tab)]);
            assert_eq!(b.texte, attendu);
        }
        let envoi = b.image(vec![touche(egui::Key::Enter)]);
        assert_eq!(envoi, Some(Action::Envoyer("gg Kappa ".into())));
        assert!(b.texte.is_empty());
        b.image(vec![]);
        assert!(b.ctx.memory(|m| m.has_focus(id_champ())));
    }

    /// Les places gardées sont exactes : la hauteur du chat est la même avec et sans elles.
    #[test]
    fn places_exactes() {
        let mut b = Banc::new(0);
        for i in 0..200 {
            let mut m = un(i);
            m.highlight = i % 7 == 0;
            m.supprime = i % 11 == 0;
            m.segments = vec![Segment::Text("mot ".repeat(1 + i % 40))];
            b.chat.push(m);
        }
        b.images(5, egui::Event::PointerGone);
        let somme = || -> f32 { PLACES.with_borrow(|p| p.places.values().map(|r| r.max.y).sum()) };
        let avant = somme();
        PLACES.with_borrow_mut(|p| p.places.clear());
        b.images(3, egui::Event::PointerGone);
        assert_eq!(avant, somme());
        assert_eq!(PLACES.with_borrow(|p| p.places.len()), 200);
    }

    /// Chat tiré à la souris : les messages cachés gardent leur place, puis tout est exact dès que la largeur ne change plus.
    #[test]
    fn largeur_qui_change() {
        let mut b = Banc::new(0);
        for i in 0..200 {
            let mut m = un(i);
            m.segments = vec![Segment::Text("mot ".repeat(1 + i % 40))];
            b.chat.push(m);
        }
        let somme = || -> f32 { PLACES.with_borrow(|p| p.places.values().map(|r| r.max.y).sum()) };
        b.images(5, egui::Event::PointerGone);
        let large = somme();
        b.largeur = 250.0;
        b.images(2, egui::Event::PointerGone);
        assert!(!b.retour_propose(), "toujours en bas");
        b.images(20, egui::Event::PointerGone);
        let etroit = somme();
        assert!(etroit > large);
        PLACES.with_borrow_mut(|p| p.places.clear());
        b.images(3, egui::Event::PointerGone);
        assert_eq!(etroit, somme());
        assert!(!b.retour_propose());
    }

    /// Plus d'emotes que la limite dans les messages : celles hors de l'écran sont libérées sans que rien ne bouge, celles de l'écran
    /// jamais, et on les retrouve en remontant. À l'arrêt, plus rien n'est demandé.
    #[test]
    fn emotes_hors_de_l_ecran_liberees() {
        const N: usize = 480;
        let mut b = Banc::new(0);
        for i in 0..N {
            let mut m = un(i);
            let (id, name) = (format!("e{i}"), "nom".to_string());
            m.segments = vec![Segment::Emote { id, name }];
            b.chat.push(m);
        }
        let ids: Vec<String> = (0..N).map(|i| format!("e{i}")).collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        b.emotes = Emotes::hors_ligne(&b.ctx, &ids);
        let demandes = b.emotes.brancher();
        let ctx = b.ctx.clone();
        let hauteurs =
            || -> f32 { PLACES.with_borrow(|p| p.places.values().map(|r| r.max.y).sum()) };
        b.images(5, egui::Event::PointerGone);
        let avant = hauteurs();
        // Le téléchargement d'une emote sans rapport fait passer le ménage.
        for i in 0..3 {
            b.emotes.charger_plus_tard(&ctx, &format!("autre{i}"));
            b.images(2, egui::Event::PointerGone);
        }
        let pretes = b.emotes.pretes();
        assert!(pretes.len() <= 400, "{} en mémoire", pretes.len());
        assert!(pretes.contains("e479") && !pretes.contains("e0"));
        assert_eq!(hauteurs(), avant);
        assert_eq!(
            demandes.try_iter().count(),
            0,
            "à l'arrêt : rien à recharger"
        );
        // Tout en haut : ce qu'on voit et ce qui est juste à côté est redemandé, une fois.
        b.images(1, dessus());
        b.image(vec![
            dessus(),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, 100_000.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            },
        ]);
        let mut revenues = 0;
        for _ in 0..60 {
            b.images(1, dessus());
            for (id, _) in demandes.try_iter().collect::<Vec<_>>() {
                b.emotes.charger_plus_tard(&ctx, &id);
                revenues += 1;
            }
        }
        assert!(b.emotes.pretes().contains("e0"));
        assert!(revenues < 200, "{revenues} rechargées");
        assert_eq!(hauteurs(), avant);
        for i in 3..6 {
            b.emotes.charger_plus_tard(&ctx, &format!("autre{i}"));
            b.images(5, dessus());
        }
        assert!(b.emotes.pretes().contains("e0"), "à l'écran : gardée");
        assert_eq!(demandes.try_iter().count(), 0, "pas de boucle");
    }

    /// Une emote qui arrive ne fait refaire que ses messages, et leurs places restent exactes.
    #[test]
    fn une_emote_ne_refait_que_ses_messages() {
        let mut b = Banc::new(0);
        for i in 0..200 {
            let mut m = un(i);
            if i == 10 {
                let (id, name) = ("25".to_string(), "UnNomDEmoteAssezLong ".repeat(8));
                m.segments = vec![Segment::Emote { id, name }];
            }
            b.chat.push(m);
        }
        b.images(5, egui::Event::PointerGone);
        let ctx = b.ctx.clone();
        b.emotes.charger_plus_tard(&ctx, "25");
        let mut seules = b.emotes.changees();
        assert!(seules.remove("25") && seules.is_empty());
        b.emotes.charger_plus_tard(&ctx, "25");
        // Repère : la place d'un autre message, faussée, est toujours là après.
        PLACES.with_borrow_mut(|p| p.places.get_mut(&20).unwrap().max.y += 1.0);
        let place = |n: u64| PLACES.with_borrow(|p| p.places[&n]);
        let (emote, autre) = (place(10), place(20));
        b.images(3, egui::Event::PointerGone);
        assert_eq!(place(20), autre);
        assert!(
            place(10).height() < emote.height(),
            "le nom devient une image"
        );
    }
}
