//! Saisie et liens du chat, sans dessin : réponse, complétion par Tab, vrai domaine d'un lien.
use crate::chat::ChatState;

/// Message auquel on répond : son identifiant Twitch et son auteur.
#[derive(Clone, Debug, PartialEq)]
pub struct Reponse {
    pub id: String,
    pub user: String,
}

/// Complétion par Tab en cours : à garder d'un appui à l'autre par le champ du chat.
#[derive(Clone, Debug, PartialEq)]
pub struct Completion {
    avant: String,
    liste: Vec<String>,
    rang: usize,
    /// Texte à mettre dans le champ.
    pub resultat: String,
}

impl Completion {
    /// Appui sur Tab : première proposition pour le dernier mot de `texte`, ou la suivante si `en_cours` a produit ce
    /// texte. `None` : rien à proposer, Tab change de champ comme d'habitude (pas de piège au clavier).
    pub fn suivante(
        en_cours: Option<Self>,
        texte: &str,
        chat: &ChatState,
        extras: Option<&crate::chat::extra::ChatExtras>,
    ) -> Option<Self> {
        let (avant, liste, rang) = match en_cours.filter(|c| c.resultat == texte) {
            Some(c) => {
                let rang = (c.rang + 1) % c.liste.len().max(1);
                (c.avant, c.liste, rang)
            }
            None => {
                let (avant, liste) = propositions(texte, chat, extras);
                (avant, liste, 0)
            }
        };
        let resultat = format!("{avant}{} ", liste.get(rang)?);
        Some(Self {
            avant,
            liste,
            rang,
            resultat,
        })
    }
}

/// Propositions pour le dernier mot de `texte` : « @début » complète les pseudos vus dans ce chat (les plus récents
/// d'abord), sinon les emotes connues dont le nom commence par ce début (sans tenir compte de la casse). Rien sous
/// deux caractères.
pub fn propositions(
    texte: &str,
    chat: &ChatState,
    extras: Option<&crate::chat::extra::ChatExtras>,
) -> (String, Vec<String>) {
    let (avant, mot) = match texte.rfind(' ') {
        Some(i) => (&texte[..=i], &texte[i + 1..]),
        None => ("", texte),
    };
    let mut liste: Vec<String> = Vec::new();
    if let Some(debut) = mot.strip_prefix('@') {
        if debut.chars().count() >= 1 {
            let d = debut.to_lowercase();
            for m in chat
                .messages
                .iter()
                .rev()
                .filter(|m| !m.systeme && !m.user.is_empty())
            {
                if m.user.to_lowercase().starts_with(&d) && !liste.iter().any(|l| l[1..] == m.user)
                {
                    liste.push(format!("@{}", m.user));
                }
            }
        }
    } else if mot.chars().count() >= 2 {
        let d = mot.to_lowercase();
        let mut noms: Vec<&String> = chat
            .emotes_vues
            .keys()
            .chain(extras.into_iter().flat_map(|x| x.emotes.keys()))
            .filter(|n| n.to_lowercase().starts_with(&d))
            .collect();
        noms.sort_by_key(|n| (n.len(), n.to_lowercase()));
        noms.dedup();
        liste = noms.into_iter().cloned().collect();
    }
    liste.truncate(50);
    (avant.to_string(), liste)
}

/// Domaine d'une adresse `http(s)://`, en minuscules, sans identifiants ni port (« exemple.com »).
pub fn domaine(url: &str) -> Option<String> {
    let reste = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    // « \ » : les navigateurs le lisent comme « / » (« arnaque.net\.twitch.tv » mène à arnaque.net).
    let hote = reste.split(['/', '\\', '?', '#']).next()?;
    let hote = hote.rsplit('@').next()?;
    let hote = hote.split(':').next()?.trim_end_matches('.').to_lowercase();
    (!hote.is_empty()).then_some(hote)
}

/// Lien à ouvrir sans confirmation : Twitch lui-même. Pour les autres, montrer d'abord le vrai `domaine` (hameçonnage).
pub fn de_confiance(domaine: &str) -> bool {
    let simple = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-');
    domaine.chars().all(simple)
        && ["twitch.tv", "twitch.com"]
            .iter()
            .any(|d| domaine == *d || domaine.ends_with(&format!(".{d}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn propositions_de_completion() {
        use crate::chat::parse::{ChatMessage, Segment};
        let mut chat = ChatState::new();
        for u in ["Alice", "bob", "alfred", "Alice"] {
            chat.push(ChatMessage {
                user: u.into(),
                login: u.to_lowercase(),
                segments: vec![Segment::Text("salut".into())],
                ..Default::default()
            });
        }
        chat.emotes_vues.insert("Kappa".into(), "25".into());
        chat.emotes_vues.insert("KappaPride".into(), "55338".into());
        let extras = crate::chat::extra::ChatExtras {
            emotes: [("KEKW".to_string(), "7tv:1".to_string())]
                .into_iter()
                .collect(),
            badges: Default::default(),
        };
        // Pseudos : les plus récents d'abord, sans doublon.
        assert_eq!(
            propositions("gg @al", &chat, None),
            (
                "gg ".to_string(),
                vec!["@Alice".to_string(), "@alfred".to_string()]
            )
        );
        // Emotes : les plus courtes d'abord, sans tenir compte de la casse, emotes 7TV comprises.
        assert_eq!(
            propositions("ka", &chat, Some(&extras)).1,
            vec!["Kappa".to_string(), "KappaPride".to_string()]
        );
        assert_eq!(
            propositions("lol ke", &chat, Some(&extras)).1,
            vec!["KEKW".to_string()]
        );
        // Trop court, ou rien de connu : pas de proposition (Tab change de champ).
        assert!(propositions("k", &chat, Some(&extras)).1.is_empty());
        assert!(propositions("zz", &chat, None).1.is_empty());
        assert!(propositions("", &chat, None).1.is_empty());
    }

    /// Tab complète, puis passe à la proposition suivante et revient à la première ; sans proposition, rien.
    #[test]
    fn tab_complete_puis_tourne() {
        let mut chat = ChatState::new();
        chat.emotes_vues.insert("Kappa".into(), "25".into());
        chat.emotes_vues.insert("KappaPride".into(), "55338".into());
        let tab = |c: Option<Completion>, t: &str| Completion::suivante(c, t, &chat, None);
        let a = tab(None, "gg ka").unwrap();
        assert_eq!(a.resultat, "gg Kappa ");
        let b = tab(Some(a.clone()), "gg Kappa ").unwrap();
        assert_eq!(b.resultat, "gg KappaPride ");
        assert_eq!(
            tab(Some(b), "gg KappaPride ").unwrap().resultat,
            "gg Kappa "
        );
        // Texte modifié depuis : la complétion repart du mot en cours.
        assert_eq!(tab(Some(a), "kappap").unwrap().resultat, "KappaPride ");
        assert_eq!(tab(None, "gg zz"), None);
    }

    #[test]
    fn domaine_d_un_lien() {
        assert_eq!(
            domaine("https://Exemple.COM/a?b").as_deref(),
            Some("exemple.com")
        );
        // Identifiants devant le vrai domaine : piège classique (« twitch.tv@arnaque.net »).
        assert_eq!(
            domaine("https://twitch.tv@arnaque.net/x").as_deref(),
            Some("arnaque.net")
        );
        assert_eq!(
            domaine("http://clips.twitch.tv:443/y").as_deref(),
            Some("clips.twitch.tv")
        );
        assert_eq!(
            domaine("https://arnaque.net\\.twitch.tv/x").as_deref(),
            Some("arnaque.net")
        );
        assert!(!de_confiance("arnaque.net%2f.twitch.tv"));
        assert_eq!(domaine("ftp://x"), None);
        assert!(de_confiance("www.twitch.tv") && de_confiance("twitch.tv"));
        assert!(!de_confiance("twitch.tv.arnaque.net") && !de_confiance("faketwitch.tv"));
    }
}
