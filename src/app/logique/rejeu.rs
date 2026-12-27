//! Chat rejoué d'une VOD : les messages du chat d'origine, demandés à Twitch par tranches autour de la position de la
//! vidéo et affichés au moment où ils avaient été écrits. Un saut dans la vidéo repart d'un chat vide.
use crate::app::*;
use crate::chat::client::ConnState;
use crate::chat::parse::ChatMessage;
use std::collections::{HashSet, VecDeque};

/// Demande de la tranche suivante quand il reste moins que ça d'avance (secondes de vidéo).
const AVANCE: f64 = 20.0;
/// Saut en arrière de plus que ça, ou en avant au-delà de ce qui est chargé + ça : chat vidé et redemandé.
const SAUT_ARRIERE: f64 = 3.0;
const SAUT_AVANT: f64 = 90.0;
/// Au plus une demande par seconde ; après une erreur réseau, pas de nouvelle demande avant 5 s.
const ESPACE: Duration = Duration::from_secs(1);
const APRES_ERREUR: Duration = Duration::from_secs(5);

pub(in crate::app) struct Rejeu {
    pub(in crate::app) video: String,
    /// Messages reçus, pas encore affichés (triés par instant dans la vidéo).
    tampon: VecDeque<(u64, ChatMessage)>,
    /// Identifiants déjà reçus (les tranches se recouvrent).
    vus: HashSet<String>,
    /// Instant de la vidéo jusqu'où le chat est chargé.
    fin: u64,
    /// Numéro de la série en cours : une réponse d'avant un saut est ignorée.
    pub(in crate::app) tour: u32,
    en_cours: bool,
    prochaine: Option<Instant>,
    derniere_pos: f64,
    /// Premier passage fait : la fenêtre chargée part de la position de départ de la vidéo.
    demarre: bool,
}

/// Instant d'un message dans la VOD, pour l'horodatage : « 1:02:03 » ou « 2:03 ».
pub(in crate::app) fn instant_vod(s: u64) -> String {
    let (h, m, sec) = (s / 3600, (s / 60) % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m}:{sec:02}")
    }
}

impl Rejeu {
    pub(in crate::app) fn new(video: &str) -> Self {
        Self {
            video: video.to_string(),
            tampon: VecDeque::new(),
            vus: HashSet::new(),
            fin: 0,
            tour: 0,
            en_cours: false,
            prochaine: None,
            derniere_pos: 0.0,
            demarre: false,
        }
    }

    /// Avance le chat jusqu'à `pos` (secondes) : messages arrivés à l'heure, saut détecté (chat vidé). Renvoie l'instant
    /// à demander à Twitch s'il en faut une tranche de plus.
    pub(in crate::app) fn avancer(
        &mut self,
        pos: f64,
        chat: &mut ChatState,
        maintenant: Instant,
        garder: &dyn Fn(&ChatMessage) -> bool,
        tiers: Option<&std::collections::HashMap<String, String>>,
    ) -> Option<u64> {
        if !self.demarre {
            self.demarre = true;
            self.fin = pos.max(0.0) as u64;
            self.derniere_pos = pos;
        }
        let saut = pos < self.derniere_pos - SAUT_ARRIERE || pos > self.fin as f64 + SAUT_AVANT;
        if saut {
            self.tampon.clear();
            self.vus.clear();
            self.fin = pos.max(0.0) as u64;
            self.tour = self.tour.wrapping_add(1);
            self.en_cours = false;
            self.prochaine = None;
            *chat = ChatState::new();
            chat.conn = ConnState::Connected;
        }
        self.derniere_pos = pos;
        while self.tampon.front().is_some_and(|(o, _)| *o as f64 <= pos) {
            if let Some((o, mut m)) = self.tampon.pop_front() {
                if !garder(&m) {
                    continue;
                }
                if let Some(t) = tiers {
                    crate::chat::extra::apply(t, &mut m.segments);
                }
                m.time = instant_vod(o);
                chat.push(m);
            }
        }
        let pret = self.prochaine.is_none_or(|t| maintenant >= t);
        if self.en_cours || !pret || (self.fin as f64) >= pos + AVANCE {
            return None;
        }
        self.en_cours = true;
        self.prochaine = Some(maintenant + ESPACE);
        Some(self.fin.max(pos.max(0.0) as u64))
    }

    /// Flux relancé (qualité, coupure) : la réponse en route sera ignorée, comme tout ce qui date d'avant. Sans cela, elle était attendue
    /// sans fin et le chat rejoué s'arrêtait.
    pub(in crate::app) fn oublier_la_demande(&mut self) {
        self.en_cours = false;
        self.prochaine = None;
    }

    /// Réponse de Twitch pour la tranche demandée à `offset` (série `tour`) ; `None` = erreur réseau.
    pub(in crate::app) fn recevoir(
        &mut self,
        tour: u32,
        offset: u64,
        r: Option<Vec<(u64, ChatMessage)>>,
        maintenant: Instant,
    ) {
        if tour != self.tour {
            return;
        }
        self.en_cours = false;
        let Some(v) = r else {
            self.prochaine = Some(maintenant + APRES_ERREUR);
            return;
        };
        let dernier = v.last().map_or(0, |(o, _)| *o);
        for (o, m) in v {
            if m.id.is_empty() || self.vus.insert(m.id.clone()) {
                let i = self.tampon.partition_point(|(x, _)| *x <= o);
                self.tampon.insert(i, (o, m));
            }
        }
        // Tranche qui n'avance pas (chat vide à cet endroit) : on saute 10 s plus loin pour ne pas boucler.
        self.fin = self.fin.max(if dernier > offset {
            dernier
        } else {
            offset + 10
        });
        // Au plus 2 000 messages d'avance gardés.
        while self.tampon.len() > 2000 {
            self.tampon.pop_back();
        }
    }
}

impl VelkaApp {
    /// Chat rejoué de la VOD en cours (pas un clip), chat affiché : messages au fil de la vidéo, tranches demandées au
    /// besoin.
    pub(in crate::app) fn tick_rejeu(&mut self, ctx: &egui::Context) {
        let video = self
            .watch
            .as_ref()
            .and_then(|w| w.vod.as_ref())
            .filter(|v| !v.clip)
            .map(|v| v.id.clone());
        let Some(video) = video.filter(|_| self.chat_ouvert_ici()) else {
            return;
        };
        if self.rejeu.as_ref().is_none_or(|r| r.video != video) {
            self.rejeu = Some(Rejeu::new(&video));
            self.chat = ChatState::new();
            self.chat.conn = ConnState::Connected;
        }
        let Some(pos) = self
            .player
            .as_ref()
            .and_then(Player::position)
            .filter(|p| p.is_finite())
        else {
            return;
        };
        let Some(r) = self.rejeu.as_mut() else {
            return;
        };
        // Mêmes filtres que le chat en direct : pseudos ignorés, bots masqués, emotes 7TV, BTTV et FFZ.
        let (ignores, bots) = (
            self.settings.chat_ignores.clone(),
            self.settings.chat_hide_bots,
        );
        let garder = |m: &crate::chat::parse::ChatMessage| {
            !crate::chat::parse::est_ignore(&ignores, &m.login)
                && !(bots && crate::chat::parse::is_bot(&m.user))
        };
        let tiers = self
            .chat_extras
            .as_ref()
            .filter(|_| self.settings.chat_third_party)
            .map(|x| &x.emotes);
        if let Some(offset) = r.avancer(pos, &mut self.chat, Instant::now(), &garder, tiers) {
            let (tx, ctx, gen, tour) = (self.tx.clone(), ctx.clone(), self.generation, r.tour);
            crate::fils::lancer(move || {
                let v = crate::twitch::fetch_commentaires(&video, offset);
                let _ = tx.send(Msg::Rejeu(gen, tour, offset, v));
                ctx.request_repaint();
            });
        }
        // Messages qui arrivent pendant la lecture : une image par seconde au moins.
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::parse::Segment;

    fn m(id: &str) -> ChatMessage {
        ChatMessage {
            id: id.into(),
            user: id.into(),
            segments: vec![Segment::Text("salut".into())],
            ..Default::default()
        }
    }

    #[test]
    fn messages_au_fil_de_la_video() {
        let t0 = Instant::now();
        let mut chat = ChatState::new();
        let mut r = Rejeu::new("1");
        assert_eq!(r.avancer(100.0, &mut chat, t0, &|_| true, None), Some(100));
        assert_eq!(
            r.avancer(100.5, &mut chat, t0, &|_| true, None),
            None,
            "une demande à la fois"
        );
        r.recevoir(
            r.tour,
            100,
            Some(vec![(98, m("a")), (105, m("b")), (130, m("c"))]),
            t0,
        );
        r.avancer(101.0, &mut chat, t0, &|_| true, None);
        assert_eq!(
            chat.messages.len(),
            1,
            "seuls les messages déjà écrits à cet instant"
        );
        assert_eq!(chat.messages[0].time, "1:38");
        r.avancer(106.0, &mut chat, t0, &|_| true, None);
        assert_eq!(chat.messages.len(), 2);
        // Tranche suivante quand il reste moins de 20 s d'avance, au plus une par seconde.
        let t1 = t0 + Duration::from_secs(2);
        assert_eq!(r.avancer(115.0, &mut chat, t1, &|_| true, None), Some(130));
        // Recouvrement : un message déjà reçu n'est pas affiché deux fois.
        r.recevoir(r.tour, 130, Some(vec![(130, m("c")), (140, m("d"))]), t1);
        r.avancer(141.0, &mut chat, t1, &|_| true, None);
        let ids: Vec<&str> = chat.messages.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c", "d"]);
    }

    #[test]
    fn flux_relance_pendant_une_demande() {
        let t0 = Instant::now();
        let mut chat = ChatState::new();
        let mut r = Rejeu::new("1");
        assert_eq!(r.avancer(100.0, &mut chat, t0, &|_| true, None), Some(100));
        r.oublier_la_demande();
        assert_eq!(r.avancer(100.0, &mut chat, t0, &|_| true, None), Some(100));
    }

    #[test]
    fn saut_dans_la_video() {
        let t0 = Instant::now();
        let mut chat = ChatState::new();
        let mut r = Rejeu::new("1");
        r.avancer(100.0, &mut chat, t0, &|_| true, None);
        let ancien_tour = r.tour;
        r.recevoir(r.tour, 100, Some(vec![(99, m("a"))]), t0);
        r.avancer(100.0, &mut chat, t0, &|_| true, None);
        assert_eq!(chat.messages.len(), 1);
        // Retour en arrière : chat vidé, nouvelle série ; la réponse d'avant le saut est ignorée.
        let t1 = t0 + Duration::from_secs(2);
        assert_eq!(r.avancer(40.0, &mut chat, t1, &|_| true, None), Some(40));
        assert!(chat.messages.is_empty());
        r.recevoir(ancien_tour, 100, Some(vec![(30, m("vieux"))]), t1);
        r.avancer(41.0, &mut chat, t1, &|_| true, None);
        assert!(chat.messages.is_empty(), "réponse d'avant le saut ignorée");
        // Saut loin en avant : pareil.
        r.recevoir(r.tour, 40, Some(vec![(40, m("b"))]), t1);
        let t2 = t1 + Duration::from_secs(2);
        assert_eq!(
            r.avancer(3000.0, &mut chat, t2, &|_| true, None),
            Some(3000)
        );
        assert!(chat.messages.is_empty());
    }

    #[test]
    fn erreur_et_chat_vide() {
        let t0 = Instant::now();
        let mut chat = ChatState::new();
        let mut r = Rejeu::new("1");
        r.avancer(0.0, &mut chat, t0, &|_| true, None);
        r.recevoir(r.tour, 0, None, t0);
        assert_eq!(
            r.avancer(1.0, &mut chat, t0 + Duration::from_secs(2), &|_| true, None),
            None,
            "attente après une erreur"
        );
        assert_eq!(
            r.avancer(1.0, &mut chat, t0 + Duration::from_secs(6), &|_| true, None),
            Some(1)
        );
        // Aucun message à cet endroit : on avance de 10 s au lieu de redemander la même tranche.
        r.recevoir(r.tour, 1, Some(Vec::new()), t0 + Duration::from_secs(6));
        assert_eq!(
            r.avancer(2.0, &mut chat, t0 + Duration::from_secs(8), &|_| true, None),
            Some(11)
        );
        assert_eq!(instant_vod(3723), "1:02:03");
    }
}
