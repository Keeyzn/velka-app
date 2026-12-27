//! Listes et menus : cadre flottant, lignes, menu du clic droit, message d'une page vide.
use super::*;
use crate::app::interface::icones::{self, Icone};
use crate::app::interface::style::{self, Texte};
use eframe::egui::{self, pos2, vec2, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui};

/// Ombre ajoutée sous ce qu'on soulève ; `k` : de combien (0 à 1).
pub fn ombre_portee(p: &egui::Painter, r: Rect, rayon: u8, k: f32) {
    let ombre = egui::Shadow {
        offset: [0, 18],
        blur: 44,
        spread: 0,
        color: style::ombre().color.gamma_multiply(k),
    };
    if k > 0.0 {
        p.add(ombre.as_shape(r, CornerRadius::same(rayon)));
    }
}

/// Fond, contour et ombre d'un panneau flottant de la taille `r`. Rend la couleur du fond.
pub fn fond_flottant(p: &egui::Painter, r: Rect) -> egui::Color32 {
    let coins = CornerRadius::same(style::R_LISTE);
    let trait_ = Stroke::new(style::TRAIT, style::palette().trait_);
    p.add(style::ombre().as_shape(r, coins));
    p.rect(
        r,
        coins,
        style::surface_flottante(),
        trait_,
        StrokeKind::Outside,
    );
    style::surface_flottante()
}

/// Cadre des menus et des listes posés au-dessus de la page.
pub fn cadre_liste() -> egui::Frame {
    let p = style::palette();
    egui::Frame::new()
        .fill(style::surface_flottante())
        .stroke(Stroke::new(style::TRAIT, p.trait_))
        .corner_radius(CornerRadius::same(style::R_LISTE))
        .inner_margin(style::MARGE_LISTE)
        .shadow(style::ombre())
}

/// Place d'une icône au bout d'une ligne de menu, marges comprises.
const PLACE_ICONE: f32 = style::ICONE + 2.0 * style::E12;
/// Largeur d'une question posée par-dessus tout.
const LARGEUR_DIALOGUE: f32 = 420.0;
/// Largeur de lecture d'un message.
const LARGEUR_MESSAGE: f32 = 560.0;

/// Ligne d'un menu, icône facultative ; `coche` : ligne à cocher.
pub fn ligne_menu(ui: &mut Ui, icone: Option<Icone>, t: &str, coche: Option<bool>) -> Response {
    let (rect, r) = ui.allocate_exact_size(
        vec2(ui.available_width(), style::H_BOUTON),
        Sense::click_and_drag(),
    );
    r.widget_info(|| match coche {
        Some(on) => egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, t),
        None => egui::WidgetInfo::labeled(egui::Role::MenuItem, true, t),
    });
    let pal = style::palette();
    fond_ligne(ui, &r, rect, Ligne::Repos);
    let p = ui.painter();
    let zone =
        |x: f32| Rect::from_center_size(pos2(x, rect.center().y), egui::Vec2::splat(style::ICONE));
    if let Some(i) = icone {
        icones::dessiner(p, zone(rect.left() + PLACE_ICONE / 2.0), i, pal.texte);
    }
    let droite = if coche.is_some() {
        PLACE_ICONE
    } else {
        style::E12
    };
    let x = rect.left() + icone.map_or(style::E12, |_| PLACE_ICONE);
    ligne(
        p,
        pos2(x, rect.center().y),
        t,
        Texte::Corps,
        pal.texte,
        rect.right() - droite - x,
    );
    if coche == Some(true) {
        icones::dessiner(
            p,
            zone(rect.right() - PLACE_ICONE / 2.0),
            Icone::Coche,
            pal.texte,
        );
    }
    r
}

/// Ligne d'un menu qui en ouvre un autre : son nom, sa valeur actuelle en gris, et un chevron.
pub fn ligne_menu_valeur(ui: &mut Ui, t: &str, valeur: &str) -> Response {
    let (rect, r) = ui.allocate_exact_size(
        vec2(ui.available_width(), style::H_BOUTON),
        Sense::click_and_drag(),
    );
    r.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::MenuItem, true, format!("{t}, {valeur}"))
    });
    let pal = style::palette();
    fond_ligne(ui, &r, rect, Ligne::Repos);
    let p = ui.painter();
    let chevron = Rect::from_center_size(
        pos2(rect.right() - PLACE_ICONE / 2.0, rect.center().y),
        egui::Vec2::splat(style::ICONE),
    );
    icones::dessiner(p, chevron, Icone::ChevronDroite, pal.discret);
    let l = rect.width() / 2.0;
    let g = mise_en_page(p, valeur, Texte::Corps, pal.discret, l, 1);
    let x = chevron.left() - style::E8 - g.size().x;
    p.galley(pos2(x, rect.center().y - g.size().y / 2.0), g, pal.discret);
    let debut = rect.left() + style::E12;
    let place = x - style::E8 - debut;
    let g = pos2(debut, rect.center().y);
    ligne(p, g, t, Texte::Corps, pal.texte, place);
    r
}

#[derive(Clone, Copy, PartialEq)]
pub enum Ligne {
    Repos,
    /// Désignée au clavier.
    Choisie,
    /// Page ouverte.
    Active,
}

/// Force du survol d'une ligne : plus léger que la ligne ouverte, on ne les confond pas. Appuyée, elle est à pleine force.
pub(super) const SURVOLEE: f32 = 0.55;

/// Fond d'une ligne de liste ou du menu de gauche, selon son état et le survol ; et son anneau de focus. Rend la couleur posée.
pub fn fond_ligne(ui: &Ui, r: &Response, rect: Rect, etat: Ligne) -> egui::Color32 {
    let pal = style::palette();
    let fond = match etat {
        Ligne::Active => pal.actif,
        Ligne::Choisie => style::survol(1.0),
        Ligne::Repos if r.is_pointer_button_down_on() => style::survol(1.0),
        Ligne::Repos => style::survol(SURVOLEE * survol(ui, r)),
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(style::R_LIGNE), fond);
    if etat != Ligne::Repos && style::contraste_eleve() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(style::R_LIGNE),
            Stroke::new(style::TRAIT, pal.trait_),
            StrokeKind::Inside,
        );
    }
    if focus_montre(r) {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(style::R_LIGNE),
            Stroke::new(trait_de_focus(), pal.texte),
            StrokeKind::Inside,
        );
    }
    fond
}

/// Menu ouvert par un bouton. `reste` : il reste ouvert quand on clique dedans (options).
pub fn menu_de(
    r: &Response,
    largeur: f32,
    reste: bool,
    cote: egui::RectAlign,
    contenu: impl FnOnce(&mut Ui),
) {
    let fermeture = if reste {
        egui::PopupCloseBehavior::CloseOnClickOutside
    } else {
        egui::PopupCloseBehavior::CloseOnClick
    };
    egui::Popup::from_toggle_button_response(r)
        .align(cote)
        .align_alternatives(&[
            egui::RectAlign::BOTTOM_END,
            egui::RectAlign::TOP_END,
            egui::RectAlign::TOP_START,
        ])
        .gap(style::E8)
        .close_behavior(fermeture)
        .frame(cadre_liste())
        .width(largeur)
        .show(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, style::ENTRE_LIGNES);
            ui.set_width(largeur);
            contenu(ui);
        });
}

/// Réglage activé ou non : son nom, et un interrupteur à droite. Toute la ligne se clique, comme les autres lignes d'un menu.
pub fn interrupteur(ui: &mut Ui, icone: Option<Icone>, t: &str, on: bool) -> Response {
    let (r, rep) = ui.allocate_exact_size(
        vec2(ui.available_width(), style::H_BOUTON),
        Sense::click_and_drag(),
    );
    rep.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, on, t));
    let pal = style::palette();
    fond_ligne(ui, &rep, r, Ligne::Repos);
    let p = ui.painter();
    let centre = pos2(
        r.right() - style::E12 - style::BASCULE.x / 2.0,
        r.center().y,
    );
    let piste = Rect::from_center_size(centre, style::BASCULE);
    peindre_bascule(ui, &rep, piste, on);
    if let Some(i) = icone {
        let centre = pos2(r.left() + PLACE_ICONE / 2.0, centre.y);
        let zone = Rect::from_center_size(centre, egui::Vec2::splat(style::ICONE));
        icones::dessiner(p, zone, i, pal.texte);
    }
    let g = pos2(
        r.left() + icone.map_or(style::E12, |_| PLACE_ICONE),
        centre.y,
    );
    let place = piste.left() - style::E8 - g.x;
    ligne(p, g, t, Texte::Corps, pal.texte, place);
    rep
}

/// Largeur qu'il faut à `interrupteur` pour que `t` tienne.
pub fn largeur_interrupteur(ui: &Ui, t: &str) -> f32 {
    largeur_texte(ui, t, Texte::Corps).ceil() + style::BASCULE.x + 2.0 * style::E12 + style::E8
}

/// La saisie d'un champ d'une ligne, sans son dessin. `nom` : lu par le lecteur d'écran.
pub(super) fn saisie_nue(
    ui: &mut Ui,
    dedans: Rect,
    id: egui::Id,
    texte: &mut String,
    nom: &str,
) -> Response {
    let rep = ui.put(
        dedans,
        egui::TextEdit::singleline(texte)
            .id(id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(Texte::Corps.police())
            .text_color(style::palette().texte)
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(dedans.width()),
    );
    ui.ctx().accesskit_node_builder(id, |n| n.set_label(nom));
    rep
}

/// Champ d'une ligne, aux coins d'une ligne. `nom` : écrit dedans tant qu'il est vide, et lu par le lecteur d'écran.
pub fn champ(ui: &mut Ui, r: Rect, id: egui::Id, texte: &mut String, nom: &str) -> Response {
    let pal = style::palette();
    let p = ui.painter().clone();
    p.rect_filled(r, style::R_LIGNE, pal.puce);
    let dedans = r.shrink2(vec2(style::E16, 0.0));
    if texte.is_empty() {
        let g = dedans.left_center();
        ligne(&p, g, nom, Texte::Corps, pal.discret, dedans.width());
    }
    let rep = saisie_nue(ui, dedans, id, texte, nom);
    let trait_ = if rep.has_focus() {
        Stroke::new(style::TRAIT_FORT, pal.texte)
    } else {
        Stroke::new(style::TRAIT, pal.discret)
    };
    p.rect_stroke(r, style::R_LIGNE, trait_, StrokeKind::Inside);
    rep
}

/// Petit titre d'un groupe de lignes, dans un menu.
pub fn titre_de_groupe(ui: &mut Ui, t: &str) {
    let (r, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), style::E24 + style::E4),
        Sense::hover(),
    );
    ligne(
        ui.painter(),
        pos2(r.left() + style::E12, r.center().y),
        t,
        Texte::Second,
        style::palette().discret,
        r.width() - 2.0 * style::E12,
    );
}

/// Question posée par-dessus tout : titre, phrases, puis l'action et « Annuler », de même largeur. `Some(true)` : action.
pub fn dialogue(
    ctx: &egui::Context,
    id: egui::Id,
    titre: &str,
    phrases: &[(Texte, &str)],
    action: &str,
) -> Option<bool> {
    let cadre = cadre_liste().inner_margin(style::E24);
    let largeur = LARGEUR_DIALOGUE.min(ctx.content_rect().width() - 4.0 * style::E24);
    let mut choix = None;
    let voile = style::voile(style::VOILE_PAGE);
    let fenetre = egui::Modal::new(id).frame(cadre).backdrop_color(voile);
    let fenetre = fenetre.show(ctx, |ui| {
        ui.set_width(largeur);
        ui.spacing_mut().item_spacing = egui::Vec2::splat(style::E8);
        texte(ui, Texte::Section, titre);
        for (niveau, t) in phrases {
            texte(ui, *niveau, t);
        }
        ui.add_space(style::E8);
        let annuler = crate::i18n::tr("Annuler");
        let l = largeur_bouton(ui, Role::Principal, false, action).max(largeur_bouton(
            ui,
            Role::Discret,
            false,
            annuler,
        ));
        ui.horizontal(|ui| {
            if bouton_de(ui, Role::Principal, None, false, action, Some(l)).clicked() {
                choix = Some(true);
            }
            if bouton_de(ui, Role::Discret, None, false, annuler, Some(l)).clicked() {
                choix = Some(false);
            }
        });
    });
    if choix.is_none() && fenetre.should_close() {
        choix = Some(false);
    }
    choix
}

/// Menu du clic droit, à la largeur de sa ligne la plus longue. `interrupteur` : il y en a un au bout d'une ligne.
/// Au-dessus de ce qui l'a ouvert, même dans la recherche, posée plus haut que les autres menus.
pub fn menu_clic_droit(
    r: &Response,
    lignes: &[&str],
    interrupteur: bool,
    contenu: impl FnOnce(&mut Ui),
) {
    if !r.context_menu_opened() && !r.secondary_clicked() {
        return;
    }
    let p = r.ctx.layer_painter(r.layer_id);
    let largeur = |t: &&str| {
        let g = super::mise_en_page(&p, t, Texte::Corps, style::BLANC, f32::INFINITY, 1);
        g.size().x
    };
    let l = lignes.iter().map(largeur).fold(0.0, f32::max);
    let droite = if interrupteur {
        style::E8 + style::BASCULE.x + style::E12
    } else {
        PLACE_ICONE
    };
    let genre = if r.layer_id.order == egui::Order::Tooltip {
        egui::PopupKind::Tooltip
    } else {
        egui::PopupKind::Menu
    };
    egui::Popup::context_menu(r)
        .kind(genre)
        .frame(cadre_liste())
        .width(
            (PLACE_ICONE + l + droite).ceil()
                + 2.0 * (f32::from(style::MARGE_LISTE) + style::TRAIT),
        )
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = style::ENTRE_LIGNES;
            contenu(ui);
        });
}

/// Message d'une page sans contenu (vide, erreur) : un titre, une phrase, une action, au milieu de la place qui reste à l'écran.
/// `reserve` : hauteur prise en bas par le mini-lecteur.
pub fn message(
    ui: &mut Ui,
    titre: &str,
    phrase: &str,
    action: Option<(Option<Icone>, &str)>,
    reserve: f32,
) -> bool {
    message_a_choix(ui, titre, phrase, action.as_slice(), reserve).is_some()
}

/// `message` avec plusieurs actions côte à côte, la plus utile d'abord. Rend le rang de celle qu'on choisit.
pub fn message_a_choix(
    ui: &mut Ui,
    titre: &str,
    phrase: &str,
    actions: &[(Option<Icone>, &str)],
    reserve: f32,
) -> Option<usize> {
    let place = ui.available_rect_before_wrap();
    let l = LARGEUR_MESSAGE.min(place.width());
    let ecrire = |t: &str, niveau: Texte| {
        let g = super::mise_en_page(ui.painter(), t, niveau, niveau.couleur(), l, usize::MAX);
        super::au_milieu(ui.painter(), &g)
    };
    let titre = ecrire(titre, Texte::Fort);
    let phrase = (!phrase.is_empty()).then(|| ecrire(phrase, Texte::Second));
    let mut h = titre.size().y;
    if let Some(g) = &phrase {
        h += style::E4 + g.size().y;
    }
    let role = |i: usize| {
        if i == 0 {
            Role::Principal
        } else {
            Role::Panneau
        }
    };
    let largeurs = actions.iter().enumerate();
    let largeurs = largeurs.map(|(i, (icone, t))| largeur_bouton(ui, role(i), icone.is_some(), t));
    let l_actions = largeurs.sum::<f32>() + style::E8 * actions.len().saturating_sub(1) as f32;
    // Pas la place : l'un sous l'autre.
    let en_ligne = l_actions <= l;
    if !actions.is_empty() {
        let rangees = if en_ligne { 1 } else { actions.len() } as f32;
        h += style::E16 + rangees * style::H_BOUTON + (rangees - 1.0) * style::E8;
    }
    // La marge du bas de la page compte : sans elle, le message la ferait défiler.
    let libre = ui.clip_rect().bottom() - place.top() - reserve - style::MARGE - h;
    let coin = pos2(
        place.center().x - l / 2.0,
        place.top() + (libre / 2.0).max(0.0),
    );
    let dans = egui::UiBuilder::new()
        .max_rect(Rect::from_min_size(coin, vec2(l, h)))
        .layout(egui::Layout::top_down(egui::Align::Center));
    let mut clic = None;
    ui.scope_builder(dans, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add(egui::Label::new(titre));
        if let Some(g) = phrase {
            ui.add_space(style::E4);
            ui.add(egui::Label::new(g));
        }
        if actions.is_empty() {
            return;
        }
        ui.add_space(style::E16);
        let mut boutons = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::splat(style::E8);
            for (i, (icone, t)) in actions.iter().enumerate() {
                if bouton(ui, role(i), *icone, t).clicked() {
                    clic = Some(i);
                }
            }
        };
        if en_ligne {
            let rangee = vec2(l_actions, style::H_BOUTON);
            ui.allocate_ui(rangee, |ui| ui.horizontal(boutons));
        } else {
            boutons(ui);
        }
    });
    clic
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La ligne survolée se voit sur le menu, sans passer pour la ligne ouverte : elle s'en distingue plus que du fond.
    #[test]
    fn survolee_n_est_pas_ouverte() {
        for theme in 0..3 {
            let p = style::palette_de(theme, false, 0);
            let teinte = p.texte.gamma_multiply(0.09 * SURVOLEE);
            let [fond, survolee, ouverte] =
                [p.cote, p.cote.blend(teinte), p.actif].map(|c| i32::from(c.g()));
            assert!((survolee - fond).abs() >= 8, "thème {theme} : invisible");
            assert!(
                (ouverte - survolee).abs() >= 8,
                "thème {theme} : confondues"
            );
        }
    }
}
