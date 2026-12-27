//! Message épinglé d'un chat. L'API officielle ne le donne qu'aux modérateurs : il vient de celle du site
//! (`twitch::fetch_autour_du_chat`), sans compte.
use super::parse::{build_segments, parse_color, Segment};
use serde_json::Value;

/// Pseudo et couleur.
pub type Auteur = (String, Option<(u8, u8, u8)>);

#[derive(Debug, Clone, PartialEq)]
pub struct Epingle {
    /// Change à chaque épinglage : un message fermé ne revient pas, le suivant si.
    pub id: String,
    /// Qui l'a épinglé ; vide si Twitch ne le dit pas.
    pub par: String,
    /// Son auteur, quand c'est quelqu'un d'autre.
    pub auteur: Option<Auteur>,
    pub segments: Vec<Segment>,
}

impl Epingle {
    /// Tout le message, liens et noms des emotes compris.
    pub fn texte(&self) -> String {
        let morceau = |s: &Segment| match s {
            Segment::Text(t) | Segment::Link(t) => t.clone(),
            Segment::Emote { name, .. } => format!(" {name} "),
        };
        self.segments.iter().map(morceau).collect()
    }
}

/// Lit le message épinglé de `pinnedChatMessages`. Un modérateur n'en épingle qu'un à la fois (documentation de Twitch, et un seul sur chacun
/// des 347 lives relevés le 27/12/2026) ; s'il y en a d'autres à côté, d'un autre genre, le sien passe devant. `Err` : réponse sans cette partie, ou d'une autre forme ; `Ok(None)` : rien d'épinglé.
pub fn lire(epingles: Option<&Value>) -> Result<Option<Epingle>, ()> {
    let liste = epingles
        .and_then(|e| e.get("edges"))
        .and_then(Value::as_array)
        .ok_or(())?;
    let noeuds = || liste.iter().filter_map(|e| e.get("node"));
    let du_moderateur = |n: &&Value| n.get("type").and_then(Value::as_str) == Some("MOD");
    let Some(n) = noeuds().find(du_moderateur).or_else(|| noeuds().next()) else {
        return Ok(None);
    };
    let texte = |chemin: &str| {
        let t = n.pointer(chemin).and_then(Value::as_str);
        t.unwrap_or_default().trim().to_owned()
    };
    let id = texte("/id");
    let morceaux = n
        .pointer("/pinnedMessage/content/fragments")
        .and_then(Value::as_array)
        .ok_or(())?;
    if id.is_empty() {
        return Err(());
    }
    let mut segments = Vec::new();
    for f in morceaux {
        let t = f.get("text").and_then(Value::as_str).unwrap_or_default();
        match f.pointer("/content/id").and_then(Value::as_str) {
            Some(id) if !id.is_empty() => segments.push(Segment::Emote {
                id: id.to_owned(),
                name: t.to_owned(),
            }),
            _ => segments.extend(build_segments(t, &[])),
        }
    }
    let vide = |s: &Segment| matches!(s, Segment::Text(t) if t.trim().is_empty());
    if segments.iter().all(vide) {
        return Ok(None);
    }
    let par = texte("/pinnedBy/displayName");
    let auteur = texte("/pinnedMessage/sender/displayName");
    let couleur = parse_color(&texte("/pinnedMessage/sender/chatColor"));
    Ok(Some(Epingle {
        id,
        auteur: (!auteur.is_empty() && auteur != par).then_some((auteur, couleur)),
        par,
        segments,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn reponse(id: &str, par: &str, fragments: Value) -> Value {
        json!({"edges": [{"node": {
            "id": id,
            "pinnedBy": {"displayName": par},
            "pinnedMessage": {
                "content": {"fragments": fragments},
                "sender": {"displayName": "Lune", "chatColor": "#2E8B57"}
            }
        }}]})
    }

    #[test]
    fn message_avec_lien_et_emote() {
        let f = json!([
            {"text": "Rediffusion, planning : https://exemple.test ", "content": null},
            {"text": "luneCoeur", "content": {"id": "304706582"}},
        ]);
        let e = lire(Some(&reponse("a1", "Modo", f))).unwrap().unwrap();
        assert_eq!((e.id.as_str(), e.par.as_str()), ("a1", "Modo"));
        assert_eq!(e.auteur, Some(("Lune".into(), Some((0x2e, 0x8b, 0x57)))));
        assert!(e
            .segments
            .contains(&Segment::Link("https://exemple.test".into())));
        assert_eq!(
            e.segments.last(),
            Some(&Segment::Emote {
                id: "304706582".into(),
                name: "luneCoeur".into()
            })
        );
    }

    /// Épinglé par son auteur : son nom n'est pas dit deux fois.
    #[test]
    fn auteur_dit_une_seule_fois() {
        let e = lire(Some(&reponse("a1", "Lune", json!([{"text": "Bonsoir"}]))));
        assert_eq!(e.unwrap().unwrap().auteur, None);
    }

    /// Deux à la fois : celui du modérateur, où qu'il soit dans la liste ; sans lui, le premier.
    #[test]
    fn plusieurs_a_la_fois() {
        let un = |id: &str, genre: &str| {
            let mut v = reponse(id, "Lune", json!([{"text": "Bonsoir"}]));
            v["edges"][0]["node"]["type"] = json!(genre);
            v["edges"][0].take()
        };
        let choisi = |v: Vec<Value>| lire(Some(&json!({ "edges": v }))).unwrap().unwrap().id;
        assert_eq!(choisi(vec![un("paye", "CHEER"), un("modo", "MOD")]), "modo");
        assert_eq!(choisi(vec![un("modo", "MOD"), un("paye", "CHEER")]), "modo");
        assert_eq!(choisi(vec![un("1", "CHEER"), un("2", "CHEER")]), "1");
    }

    /// Rien d'épinglé, et une réponse dont la forme a changé : deux choses différentes, aucune ne panique.
    #[test]
    fn rien_ou_autre_forme() {
        assert_eq!(lire(Some(&json!({"edges": []}))), Ok(None));
        let vide = reponse("a1", "Lune", json!([{"text": "  "}]));
        assert_eq!(lire(Some(&vide)), Ok(None));
        for v in [
            json!(null),
            json!({}),
            json!({"edges": 3}),
            json!({"edges": [{"node": {"id": "x"}}]}),
            reponse("", "Lune", json!([{"text": "a"}])),
        ] {
            assert_eq!(lire(Some(&v)), Err(()), "{v}");
        }
        assert_eq!(lire(None), Err(()));
    }
}
