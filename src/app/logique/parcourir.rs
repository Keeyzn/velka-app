//! Page « Parcourir » : catégories les plus regardées, puis lives d'une catégorie, dans la langue de l'interface ou dans
//! toutes les langues. À chaque image de la page : `demander_categories`, et `demander_lives_categorie` si une est ouverte.
use crate::app::*;

/// Âge au-delà duquel les catégories ou les lives d'une catégorie sont redemandés.
const RECHARGE: Duration = Duration::from_secs(300);

/// État de la page : catégories (heure de la réponse, liste ou erreur), catégorie ouverte, ses lives par
/// (catégorie, toutes langues), demandes en cours et choix de langue.
#[derive(Default)]
pub(in crate::app) struct Parcourir {
    pub(in crate::app) categories: Option<(Instant, Option<Vec<crate::twitch::Categorie>>)>,
    pub(in crate::app) categories_en_cours: bool,
    pub(in crate::app) categorie: Option<String>,
    pub(in crate::app) lives: HashMap<(String, bool), ListeDeLives>,
    pub(in crate::app) lives_en_cours: bool,
    pub(in crate::app) toutes_langues: bool,
    /// Catégories ouvertes depuis la recherche : elles ne sont pas toujours parmi `categories`.
    pub(in crate::app) cherchees: Vec<crate::twitch::Categorie>,
    /// Combien de fois une catégorie a été ouverte, et le numéro de l'ouverture à l'écran (Retour en rend une plus ancienne).
    ouvertures: u32,
    pub(in crate::app) ouverture: u32,
}

impl Parcourir {
    pub(in crate::app) fn recevoir_categories(
        &mut self,
        recues: Option<Vec<crate::twitch::Categorie>>,
        ici: Instant,
    ) {
        let avant = self.categories.take().and_then(|(_, l)| l);
        self.categories = Some((ici, recues.or(avant)));
    }

    /// Ce qu'on sait de la catégorie `jeu`.
    pub(in crate::app) fn fiche(&self, jeu: &str) -> Option<&crate::twitch::Categorie> {
        let listees = self.categories.iter().filter_map(|(_, l)| l.as_ref());
        listees
            .flatten()
            .chain(self.cherchees.iter().rev())
            .find(|c| c.nom == jeu)
    }
}

/// Catégories proposées par la recherche : le texte voulu et depuis quand, celui de la liste, et la demande en cours.
#[derive(Default)]
pub(in crate::app) struct JeuxCherches {
    voulu: String,
    depuis: Option<Instant>,
    pour: String,
    en_cours: bool,
    liste: Vec<crate::twitch::Categorie>,
}

impl JeuxCherches {
    pub(in crate::app) fn recevoir(&mut self, texte: String, liste: Vec<crate::twitch::Categorie>) {
        self.en_cours = false;
        if texte == self.voulu {
            self.pour = texte;
            self.liste = liste;
        }
    }

    /// Celles du texte cherché ; pendant la demande suivante, les précédentes qui le contiennent encore.
    pub(in crate::app) fn trouves(&self) -> impl Iterator<Item = &crate::twitch::Categorie> {
        let a_jour = self.pour == self.voulu;
        let garde = move |c: &&crate::twitch::Categorie| {
            a_jour || c.affiche.to_lowercase().contains(&self.voulu)
        };
        self.liste
            .iter()
            .filter(|_| !self.voulu.is_empty())
            .filter(garde)
    }

    pub(in crate::app) fn a_jour(&self) -> bool {
        self.pour == self.voulu
    }
}

impl VelkaApp {
    /// Demande les catégories qui ressemblent au texte de la recherche, un peu après la dernière touche.
    pub(in crate::app) fn tick_jeux(&mut self, ctx: &egui::Context) {
        let voulu = crate::twitch::jeu_cherche(&self.input).unwrap_or_default();
        let j = &mut self.jeux_cherches;
        if voulu != j.voulu {
            j.voulu = voulu;
            j.depuis = Some(Instant::now());
        }
        if j.voulu.is_empty() {
            j.pour.clear();
            j.liste.clear();
            return;
        }
        if j.a_jour() || j.en_cours {
            return;
        }
        let attente =
            SUGGEST_DEBOUNCE.saturating_sub(j.depuis.map_or(Duration::ZERO, |t| t.elapsed()));
        if !attente.is_zero() {
            ctx.request_repaint_after(attente);
            return;
        }
        j.en_cours = true;
        let (tx, ctx, texte) = (self.tx.clone(), ctx.clone(), j.voulu.clone());
        crate::fils::lancer(move || {
            let liste = crate::twitch::fetch_jeux(&texte);
            let _ = tx.send(Msg::Jeux(texte, liste));
            ctx.request_repaint();
        });
    }

    /// Ouvre une catégorie, en haut de sa page.
    pub(in crate::app) fn ouvrir_categorie(&mut self, ctx: &egui::Context, jeu: String) {
        self.parcourir.ouvertures += 1;
        self.parcourir.ouverture = self.parcourir.ouvertures;
        self.parcourir.categorie = Some(jeu);
        self.aller(ctx, View::Parcourir);
    }

    fn langue_parcourir(&self, toutes: bool) -> Option<&'static str> {
        if toutes {
            return None;
        }
        let code = crate::i18n::LANGUAGES
            .get(usize::from(self.settings.language))
            .map_or("en", |l| l.code);
        crate::twitch::langue_twitch(code)
    }

    pub(in crate::app) fn demander_categories(&mut self, ctx: &egui::Context) {
        let perime = self
            .parcourir
            .categories
            .as_ref()
            .is_none_or(|(t, _)| t.elapsed() > RECHARGE);
        if !perime || self.parcourir.categories_en_cours {
            return;
        }
        self.parcourir.categories_en_cours = true;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::fils::lancer(move || {
            let _ = tx.send(Msg::Categories(crate::twitch::fetch_categories()));
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn demander_lives_categorie(
        &mut self,
        ctx: &egui::Context,
        jeu: &str,
        toutes: bool,
    ) {
        let cle = (jeu.to_string(), toutes);
        let perime = self
            .parcourir
            .lives
            .get(&cle)
            .is_none_or(|(t, _)| t.elapsed() > RECHARGE);
        if !perime || self.parcourir.lives_en_cours {
            return;
        }
        self.parcourir.lives_en_cours = true;
        let (tx, ctx, jeu, langue) = (
            self.tx.clone(),
            ctx.clone(),
            jeu.to_string(),
            self.langue_parcourir(toutes),
        );
        crate::fils::lancer(move || {
            let v = crate::twitch::fetch_lives_categorie(&jeu, langue);
            let _ = tx.send(Msg::LivesCategorie(jeu, toutes, v));
            ctx.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un rechargement raté garde la liste, et attend le prochain comme les autres.
    #[test]
    fn categories_gardees_sans_redemander_sans_fin() {
        let t = Instant::now();
        let mut p = Parcourir::default();
        p.recevoir_categories(None, t);
        assert_eq!(p.categories, Some((t, None)), "rien à garder : erreur");
        p.recevoir_categories(Some(Vec::new()), t);
        let ici = t + RECHARGE;
        p.recevoir_categories(None, ici);
        assert_eq!(p.categories, Some((ici, Some(Vec::new()))));
    }

    #[test]
    fn jeux_pendant_la_saisie() {
        let jeu = |n: &str| crate::twitch::Categorie {
            nom: n.into(),
            affiche: n.into(),
            spectateurs: 1,
            jaquette: String::new(),
        };
        let mut j = JeuxCherches {
            voulu: "gr".into(),
            ..Default::default()
        };
        j.recevoir(
            "gr".into(),
            vec![jeu("Grand Theft Auto V"), jeu("Grounded")],
        );
        assert_eq!(j.trouves().count(), 2);
        // Texte complété, réponse pas encore là : celles qui conviennent encore restent.
        j.voulu = "grand".into();
        assert!(!j.a_jour());
        assert_eq!(j.trouves().count(), 1);
        // Une réponse en retard, pour un ancien texte, est ignorée.
        j.recevoir("gr".into(), Vec::new());
        assert_eq!(j.trouves().count(), 1);
        j.voulu.clear();
        assert_eq!(j.trouves().count(), 0, "champ vidé");
    }
}
