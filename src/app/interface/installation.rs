//! Premier lancement : une phrase, un seul bouton, et la barre qui prend sa place. Rien ne bouge d'une étape à l'autre.
use super::composants::{self as c, Role};
use super::icones::Icone;
use super::style::{self, Texte};
use crate::app::logique::outils::{mega_octets, Etape};
use crate::app::*;
use crate::i18n::tr;
use eframe::egui::{pos2, vec2, Rect, Sense, Ui, Vec2};

const LOGO: f32 = 72.0;
/// Fenêtre basse ou étroite : tout se resserre.
const LOGO_PETIT: f32 = 56.0;
const BASSE: f32 = 500.0;
const ETROITE: f32 = 760.0;
/// Largeurs, au plus : titre, phrases, barre, détails.
const TITRE: f32 = 640.0;
const PHRASE: f32 = 500.0;
const BARRE: f32 = 320.0;
const DETAILS: f32 = 460.0;
/// Hauteur d'un composant dans les détails.
const LIGNE: f32 = 28.0;
/// L'ensemble est un peu au-dessus du milieu : au milieu exact, il semble bas.
const AU_DESSUS: f32 = 0.02;

fn id() -> egui::Id {
    egui::Id::unique("installation")
}

/// Lignes centrées ; les phrases sont en gris, sous le titre.
fn ecrire(ui: &Ui, t: &str, niveau: Texte, largeur: f32) -> std::sync::Arc<egui::Galley> {
    let l = largeur.min(ui.max_rect().width());
    let encre = if niveau == Texte::Corps {
        style::palette().discret
    } else {
        niveau.couleur()
    };
    let g = c::mise_en_page(ui.painter(), t, niveau, encre, l, usize::MAX);
    c::au_milieu(ui.painter(), &g)
}

impl VelkaApp {
    pub(super) fn installation_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let zone = ui.max_rect();
        let haut = Rect::from_min_size(zone.min, vec2(zone.width(), super::titre::HAUTEUR));
        super::titre::zone_de_deplacement(ui, ctx, haut, "premier");
        // Seulement si tout ne tient pas : détails ouverts dans une très petite fenêtre.
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show_viewport(ui, |ui, _| {
                self.contenu_de_l_installation(ui, ctx, zone.size())
            });
        // Sans voile : il mordrait sur le logo dans une fenêtre très étroite.
        super::titre::boutons_de_fenetre(ui, ctx, zone, style::palette().texte);
    }

    fn contenu_de_l_installation(&mut self, ui: &mut Ui, ctx: &egui::Context, fenetre: Vec2) {
        let petite = fenetre.y < BASSE || fenetre.x < ETROITE;
        let (logo, sous_logo, sous_phrase) = if petite {
            (LOGO_PETIT, style::E16, style::E20)
        } else {
            (LOGO, style::E24, style::MARGE)
        };
        let page = ui.max_rect();
        let dans = Rect::from_min_max(
            pos2(page.left() + style::MARGE, page.top()),
            pos2(page.right() - style::MARGE, page.bottom()),
        );
        let etape = self.etape_de_l_installation();
        let accueil = tr("Quelques composants sont nécessaires pour lire les lives Twitch.");
        let (titre, phrase) = match &etape {
            Etape::Depart | Etape::EnCours(..) => (tr("Bienvenue dans Velka"), accueil),
            Etape::Echec {
                connexion: true, ..
            } => (
                tr("Connexion impossible"),
                tr("Vérifiez votre connexion. Ce qui est déjà installé est gardé."),
            ),
            Etape::Echec { raison, .. } => (tr("Installation impossible"), raison.as_str()),
            Etape::Finie => (tr("C'est prêt"), tr("Velka s'ouvre.")),
        };
        let cle = id().with("details");
        let finie = etape == Etape::Finie;
        let ouverts = ctx.data(|d| d.get_temp(cle)).unwrap_or(false) && !finie;
        let k = style::anime(ctx, cle, ouverts, style::duree_d_un_choix());

        let dessiner = egui::UiBuilder::new()
            .max_rect(dans)
            .layout(egui::Layout::top_down(egui::Align::Center));
        ui.scope_builder(dessiner, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let titre = ecrire(ui, titre, Texte::Vedette, TITRE);
            let phrase = ecrire(ui, phrase, Texte::Corps, PHRASE);
            // Le logo et le titre sont où ils étaient au départ, quelle que soit l'étape.
            let bloc = |phrase: f32| {
                let texte = Texte::Vedette.interligne() + style::E8 + phrase;
                let bas = style::H_GRAND + style::E12 + c::H_DETAILS;
                logo + sous_logo + texte + sous_phrase + bas
            };
            let depart = bloc(ecrire(ui, accueil, Texte::Corps, PHRASE).size().y);
            let place = ((fenetre.y - depart) / 2.0 - fenetre.y * AU_DESSUS).max(style::E24);
            let details = self.hauteur_des_details(ui, &etape);
            let pris = bloc(phrase.size().y) + titre.size().y - Texte::Vedette.interligne();
            let entier = (fenetre.y - pris - details - style::E24).clamp(style::E24, place);
            ui.add_space(egui::lerp(place..=entier, k));

            let (r, _) = ui.allocate_exact_size(Vec2::splat(logo), Sense::hover());
            c::logo_en_grand(ui, r);
            ui.add_space(sous_logo);
            c::titre_d_ecran(ui, titre);
            ui.add_space(style::E8);
            ui.add(egui::Label::new(phrase));
            ui.add_space(sous_phrase);
            self.action_de_l_installation(ui, ctx, &etape);
            if finie {
                return;
            }
            ui.add_space(style::E12);
            if c::bouton_de_details(ui, tr("Détails"), ouverts).clicked() {
                ctx.data_mut(|d| d.insert_temp(cle, !ouverts));
                ctx.request_repaint();
            }
            if k > 0.0 {
                ui.scope(|ui| {
                    ui.set_opacity(k);
                    self.details_de_l_installation(ui, &etape);
                });
            }
        });
    }

    /// Le bouton, ou à sa place exacte la barre et où elle en est.
    fn action_de_l_installation(&mut self, ui: &mut Ui, ctx: &egui::Context, etape: &Etape) {
        let (part, pose) = match etape {
            Etape::EnCours(part, pose) => (*part, *pose),
            Etape::Finie => (1.0, true),
            Etape::Depart | Etape::Echec { .. } => {
                let (icone, t) = if *etape == Etape::Depart {
                    let t = tr("Installer").to_owned();
                    let taille = self.reste_a_telecharger().map(mega_octets);
                    let t = taille.map_or(t.clone(), |o| format!("{t} ({o})"));
                    (Icone::Telechargement, t)
                } else {
                    (Icone::Actualiser, tr("Réessayer").to_owned())
                };
                let r = c::bouton(ui, Role::Grand, Some(icone), &t);
                // Entrée suffit, sans passer par Tab.
                if ctx.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                if r.clicked() {
                    self.start_install(ctx);
                }
                return;
            }
        };
        let a = c::avancement_reel(ctx, id(), part);
        let texte = if *etape == Etape::Finie {
            None
        } else if pose {
            Some(tr("Installation en cours…"))
        } else {
            Some(tr("Téléchargement…"))
        };
        c::grande_barre(ui, BARRE, &a, texte);
    }

    fn hauteur_des_details(&self, ui: &Ui, etape: &Etape) -> f32 {
        let phrases = phrases_des_details(etape);
        let h = |t: &&str| style::E8 + ecrire(ui, t, Texte::Second, DETAILS).size().y;
        style::E8 + LIGNE * self.rows.len() as f32 + phrases.iter().map(h).sum::<f32>()
    }

    /// Ce qui est installé, où, et le message exact d'une coupure.
    fn details_de_l_installation(&self, ui: &mut Ui, etape: &Etape) {
        ui.add_space(style::E8);
        let l = DETAILS.min(ui.available_width());
        for r in &self.rows {
            let nom = match r.tool {
                Tool::Streamlink => tr("Accès aux lives"),
                Tool::Libmpv => tr("Lecteur vidéo"),
            };
            let etat = match r.status {
                ToolStatus::Ready => tr("Installé"),
                ToolStatus::Installing(f, _) if f >= tools::TELECHARGE => {
                    tr("Installation en cours…")
                }
                ToolStatus::Installing(f, _) if f > 0.0 => tr("Téléchargement…"),
                _ => tr("À installer"),
            };
            c::ligne_de_details(ui, vec2(l, LIGNE), [nom, r.tool.label()], etat);
        }
        for t in phrases_des_details(etape) {
            ui.add_space(style::E8);
            let g = ecrire(ui, t, Texte::Second, DETAILS);
            ui.add(egui::Label::new(g));
        }
    }
}

fn phrases_des_details(etape: &Etape) -> Vec<&str> {
    let ou = tr("Ils sont installés dans votre dossier utilisateur, sans droits administrateur.");
    let mut v = vec![ou];
    if let Etape::Echec {
        connexion: true,
        raison,
    } = etape
    {
        v.push(raison);
    }
    v
}
