//! Chat Twitch intégré : connexion IRC, analyse des messages, emotes.
#![cfg_attr(not(test), deny(clippy::indexing_slicing))] // données reçues du réseau, aucune indexation qui panique
pub mod client;
pub mod emotes;
pub mod epingle;
pub mod extra;
#[cfg(test)]
mod nonreg;
pub mod parse;
pub mod raid;
pub mod saisie;

use client::{AuthState, ConnState};
use parse::ChatMessage;
use std::collections::VecDeque;

/// Nombre maximal de messages gardés en mémoire.
pub const MAX_MESSAGES: usize = 500;

pub struct ChatState {
    pub messages: VecDeque<ChatMessage>,
    pub conn: ConnState,
    pub auth: AuthState,
    /// La chaîne est en mode « followers-only ».
    pub followers_only: bool,
    /// Notre compte est modérateur, VIP, diffuseur ou abonné (dispensé du mode followers-only).
    pub exempt: bool,
    /// Numéro propre à ce chat (un nouveau à chaque chaîne ouverte) : l'affichage garde la taille des messages d'un
    /// chat à l'autre sans les confondre (mémoire des places du dessin).
    pub numero: u64,
    /// Messages reçus depuis l'ouverture : le plus ancien gardé est le numéro `recus - messages.len()`.
    pub recus: u64,
    /// Modes du chat connus (`ROOMSTATE`).
    pub lent: u32,
    pub abonnes: bool,
    pub emotes_seules: bool,
    /// Notre couleur et nos badges dans ce chat (`USERSTATE`).
    pub ma_couleur: Option<(u8, u8, u8)>,
    pub mes_badges: Vec<String>,
    /// Emotes vues dans ce chat (nom, identifiant) : celles de nos propres messages, que Twitch ne nous renvoie pas,
    /// s'affichent en image. Au plus `EMOTES_VUES_MAX`.
    pub emotes_vues: std::collections::HashMap<String, String>,
    /// Raid parti de cette chaîne (compte connecté) : destination (login, nom affiché) et spectateurs envoyés.
    pub raid: Option<(String, String, u64)>,
    pub epingle: Option<epingle::Epingle>,
    /// Message épinglé fermé (`Epingle::id`) : il attend derrière la punaise, le suivant se montre.
    pub epingle_ferme: Option<String>,
    /// Le message épinglé, fermé ou non, dit que ce live est une rediffusion.
    pub epingle_rediffusion: bool,
    /// Message épinglé long, montré en entier.
    pub epingle_deplie: bool,
    /// Étiquettes du live de cette chaîne, reçues avec le message épinglé.
    pub etiquettes: Vec<String>,
}

const EMOTES_VUES_MAX: usize = 2000;

impl ChatState {
    /// Retient les emotes d'un message reçu.
    pub fn retenir_emotes(&mut self, m: &ChatMessage) {
        for s in &m.segments {
            if let parse::Segment::Emote { id, name } = s {
                if self.emotes_vues.len() < EMOTES_VUES_MAX || self.emotes_vues.contains_key(name) {
                    self.emotes_vues.insert(name.clone(), id.clone());
                }
            }
        }
    }

    pub fn new() -> Self {
        static NUMERO: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        Self {
            messages: VecDeque::new(),
            conn: ConnState::Connecting,
            auth: AuthState::Anonymous,
            followers_only: false,
            exempt: false,
            numero: NUMERO.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            recus: 0,
            lent: 0,
            abonnes: false,
            emotes_seules: false,
            ma_couleur: None,
            mes_badges: Vec::new(),
            emotes_vues: std::collections::HashMap::new(),
            raid: None,
            epingle: None,
            epingle_ferme: None,
            epingle_deplie: false,
            epingle_rediffusion: false,
            etiquettes: Vec::new(),
        }
    }

    /// Messages retirés par la modération : gardés, marqués (affichés en rouge).
    pub fn supprimer(&mut self, s: &parse::Suppression) {
        use parse::Suppression as S;
        for m in self.messages.iter_mut().filter(|m| !m.systeme) {
            let vise = match s {
                S::Message(id) => m.id == *id,
                S::Compte(login) => m.login == *login,
                S::Tout => true,
            };
            if vise {
                m.supprime = true;
            }
        }
    }

    /// Un autre message épinglé se montre, replié.
    pub fn epingler(&mut self, e: Option<epingle::Epingle>) {
        let id = |e: &Option<epingle::Epingle>| e.as_ref().map(|e| e.id.clone());
        if id(&self.epingle) != id(&e) {
            self.epingle_deplie = false;
        }
        self.epingle_rediffusion = e
            .as_ref()
            .is_some_and(|e| crate::rediffusion::le_message_le_dit(&e.texte()));
        self.epingle = e;
    }

    pub fn modes(&mut self, m: parse::Modes) {
        if let Some(n) = m.lent {
            self.lent = n;
        }
        if let Some(b) = m.abonnes {
            self.abonnes = b;
        }
        if let Some(b) = m.emotes {
            self.emotes_seules = b;
        }
    }

    /// Notre dernier message (envoyé par `moi`, encore marqué envoyé) est refusé par Twitch : il est marqué, et la
    /// raison s'affiche juste dessous.
    pub fn refuser(&mut self, moi: &str, raison: String) {
        if let Some(m) = self.messages.iter_mut().rev().find(|m| {
            m.id.is_empty() && !m.systeme && !m.refuse && m.user.eq_ignore_ascii_case(moi)
        }) {
            m.refuse = true;
        }
        self.push(ChatMessage {
            segments: vec![parse::Segment::Text(raison)],
            systeme: true,
            ..Default::default()
        });
    }

    pub fn push(&mut self, m: ChatMessage) {
        if self.messages.len() >= MAX_MESSAGES {
            self.messages.pop_front();
        }
        self.messages.push_back(m);
        self.recus += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limite_de_messages() {
        let mut s = ChatState::new();
        for i in 0..(MAX_MESSAGES + 50) {
            s.push(ChatMessage {
                id: String::new(),
                user: i.to_string(),
                color: None,
                segments: vec![],
                is_action: false,
                is_reply: false,
                is_mention: false,
                highlight: false,
                time: String::new(),
                badges: Vec::new(),
                ..Default::default()
            });
        }
        assert_eq!(s.messages.len(), MAX_MESSAGES);
        assert_eq!(s.messages.front().map(|m| m.user.as_str()), Some("50"));
    }

    fn msg(id: &str, login: &str) -> ChatMessage {
        ChatMessage {
            id: id.into(),
            user: login.into(),
            login: login.into(),
            ..Default::default()
        }
    }

    /// Fermé, il le reste tant que c'est le même ; le suivant se montre, replié.
    #[test]
    fn message_epingle_suivant() {
        let e = |id: &str| {
            Some(epingle::Epingle {
                id: id.into(),
                par: String::new(),
                auteur: None,
                segments: vec![],
            })
        };
        let mut s = ChatState::new();
        s.epingler(e("1"));
        (s.epingle_deplie, s.epingle_ferme) = (true, Some("1".into()));
        s.epingler(e("1"));
        assert!(s.epingle_deplie);
        // Fermé, il dit toujours que c'est une rediffusion ; remplacé ou retiré, non.
        let mut dit = e("1");
        if let Some(e) = &mut dit {
            e.segments = vec![parse::Segment::Text("C'est une rediffusion en live".into())];
        }
        s.epingler(dit);
        assert!(s.epingle_rediffusion && s.epingle_ferme.is_some());
        s.epingler(None);
        assert!(!s.epingle_rediffusion);
        s.epingler(e("1"));
        s.epingle_deplie = true;
        s.epingler(e("2"));
        assert!(!s.epingle_deplie);
        assert_ne!(s.epingle_ferme, s.epingle.map(|e| e.id));
    }

    #[test]
    fn suppressions_gardees_et_marquees() {
        use parse::Suppression as S;
        let mut s = ChatState::new();
        for (id, l) in [("1", "a"), ("2", "b"), ("3", "a"), ("4", "c")] {
            s.push(msg(id, l));
        }
        s.supprimer(&S::Message("2".into()));
        s.supprimer(&S::Compte("a".into()));
        let marques: Vec<bool> = s.messages.iter().map(|m| m.supprime).collect();
        assert_eq!(marques, [true, true, true, false]);
        assert_eq!(
            s.messages.len(),
            4,
            "rien n'est retiré, tout reste lisible en rouge"
        );
        s.supprimer(&S::Tout);
        assert!(s.messages.iter().all(|m| m.supprime));
    }

    #[test]
    fn notre_message_refuse() {
        let mut s = ChatState::new();
        s.push(msg("", "Moi"));
        s.push(msg("9", "autre"));
        s.refuser("moi", "raison".into());
        assert!(s.messages[0].refuse && !s.messages[1].refuse);
        let info = s.messages.back().unwrap();
        assert!(info.systeme && info.segments == vec![parse::Segment::Text("raison".into())]);
        // Deuxième refus sans nouveau message : rien d'autre n'est marqué, la raison s'affiche quand même.
        s.refuser("moi", "encore".into());
        assert_eq!(s.messages.iter().filter(|m| m.refuse).count(), 1);
        // Les lignes de l'application ne sont jamais marquées supprimées.
        s.supprimer(&parse::Suppression::Tout);
        assert!(s.messages.iter().filter(|m| m.systeme).all(|m| !m.supprime));
    }

    /// Notre message (que Twitch ne renvoie pas) : une emote Twitch déjà vue dans le chat s'affiche en image.
    #[test]
    fn emotes_de_nos_messages() {
        let mut s = ChatState::new();
        let recu = parse::to_chat_message(
            &parse::parse_line("@emotes=25:0-4;display-name=A :a!a@a PRIVMSG #c :Kappa").unwrap(),
            None,
        )
        .unwrap();
        s.retenir_emotes(&recu);
        let mut seg = parse::build_segments("gg Kappa https://x.test", &[]);
        extra::apply(&s.emotes_vues, &mut seg);
        assert!(seg.contains(&parse::Segment::Emote {
            id: "25".into(),
            name: "Kappa".into()
        }));
        assert!(seg.contains(&parse::Segment::Link("https://x.test".into())));
    }

    #[test]
    fn pseudos_ignores() {
        let mut l = String::new();
        parse::ajouter_ignore(&mut l, "Troll");
        parse::ajouter_ignore(&mut l, "troll");
        parse::ajouter_ignore(&mut l, "spam_bot");
        assert_eq!(l, "troll, spam_bot");
        assert!(parse::est_ignore(&l, "TROLL") && parse::est_ignore(" @Troll ,x", "troll"));
        assert!(!parse::est_ignore(&l, "trol") && !parse::est_ignore(&l, ""));
        let mut v = "a,".to_string();
        parse::ajouter_ignore(&mut v, "b");
        assert_eq!(v, "a, b");
    }

    #[test]
    fn modes_mis_a_jour_par_morceaux() {
        let mut s = ChatState::new();
        s.modes(parse::Modes {
            lent: Some(30),
            abonnes: Some(true),
            emotes: Some(false),
        });
        s.modes(parse::Modes {
            lent: Some(0),
            ..Default::default()
        });
        assert_eq!((s.lent, s.abonnes, s.emotes_seules), (0, true, false));
    }
}
