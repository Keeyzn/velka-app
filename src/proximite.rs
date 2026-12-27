//! Ce qu'un nom de chaîne a de commun avec le texte cherché. Le même ordre partout où l'on cherche une chaîne.

/// Du plus proche au plus éloigné.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Proximite {
    Exact,
    /// Le même, aux espaces, aux « _ » et aux zéros près : « jl remy » et `jlremy`, « hugo » et `hug0`.
    Pareil,
    Debut,
    Dedans,
    /// Commence presque pareil : « jl remmy » et `jlremy`.
    Proche,
    /// Rien de commun qu'on voie.
    Autre,
}

/// Une faute est admise à partir de cette longueur, deux à partir de l'autre : plus court, tout se ressemble.
const UNE_FAUTE: usize = 5;
const DEUX_FAUTES: usize = 8;

/// Le texte cherché : le nom d'un lien Twitch, sinon ce qui est tapé, sans « @ » ni « # ».
fn cherche(texte: &str) -> String {
    crate::login::normalize(texte)
        .unwrap_or_else(|| texte.trim().trim_start_matches(['@', '#']).to_lowercase())
}

/// Sans espace ni « _ » ; un zéro se lit « o » : une chaîne connue sous son nom peut s'écrire avec.
fn serre(s: &str) -> Vec<char> {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '_')
        .map(|c| if c == '0' { 'o' } else { c })
        .collect()
}

pub fn proximite(texte: &str, nom: &str) -> Proximite {
    let (texte, nom) = (cherche(texte), nom.to_lowercase());
    if texte.is_empty() {
        return Proximite::Autre;
    }
    let (t, n) = (serre(&texte), serre(&nom));
    let contient = |f: &dyn Fn(&[char]) -> bool| !t.is_empty() && f(&t);
    if texte == nom {
        Proximite::Exact
    } else if contient(&|t| t == n) {
        Proximite::Pareil
    } else if nom.starts_with(&texte) || contient(&|t| n.starts_with(t)) {
        Proximite::Debut
    } else if nom.contains(&texte) || contient(&|t| n.windows(t.len()).any(|m| m == t)) {
        Proximite::Dedans
    } else if presque(&t, &n) {
        Proximite::Proche
    } else {
        Proximite::Autre
    }
}

/// `nom` commence comme `t`, à une ou deux fautes près. La première lettre doit être la bonne.
fn presque(t: &[char], nom: &[char]) -> bool {
    let admises = match t.len() {
        n if n >= DEUX_FAUTES => 2,
        n if n >= UNE_FAUTE => 1,
        _ => return false,
    };
    t.first() == nom.first() && fautes(t, nom) <= admises
}

/// Lettres ajoutées, oubliées, changées ou échangées avec la suivante entre `t` et le début de `nom` le plus ressemblant.
fn fautes(t: &[char], nom: &[char]) -> usize {
    let mut avant: Vec<usize> = Vec::new();
    let mut ligne: Vec<usize> = (0..=nom.len()).collect();
    for i in 1..=t.len() {
        let mut suite = vec![i];
        for j in 1..=nom.len() {
            let change = ligne[j - 1] + usize::from(t[i - 1] != nom[j - 1]);
            let mut n = change.min(ligne[j] + 1).min(suite[j - 1] + 1);
            if i > 1 && j > 1 && t[i - 1] == nom[j - 2] && t[i - 2] == nom[j - 1] {
                n = n.min(avant[j - 2] + 1);
            }
            suite.push(n);
        }
        avant = std::mem::replace(&mut ligne, suite);
    }
    ligne.into_iter().min().unwrap_or(t.len())
}

/// Les noms qui ressemblent à `texte`, du plus proche au plus éloigné ; à égalité, leur ordre est gardé.
pub fn trouver(texte: &str, noms: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut v: Vec<_> = noms
        .into_iter()
        .map(|l| (proximite(texte, &l), l))
        .filter(|(p, _)| *p != Proximite::Autre)
        .collect();
    v.sort_by_key(|(p, _)| *p);
    v.into_iter().map(|(_, l)| l).collect()
}

/// Les noms proposés pour `texte`, du plus proche au plus éloigné, puis selon `cle`. Twitch complète ses réponses avec des lives
/// populaires sans rapport : ils ne restent, dans son ordre, que si aucun nom ne ressemble au texte (une chaîne qui a changé
/// de nom, par exemple).
pub fn classer<K: Ord>(texte: &str, noms: Vec<String>, cle: impl Fn(&str) -> K) -> Vec<String> {
    let mut proches = trouver(texte, noms.iter().cloned());
    if proches.is_empty() {
        return noms;
    }
    proches.sort_by_cached_key(|l| (proximite(texte, l), cle(l)));
    proches
}

#[cfg(test)]
mod tests {
    use super::Proximite::*;
    use super::*;

    #[test]
    fn du_plus_proche_au_plus_eloigne() {
        for (texte, nom, voulu) in [
            ("jl", "jlremy", Debut),
            ("jl", "lynx_arcade", Autre),
            ("JLRemy", "jlremy", Exact),
            ("@jlremy", "jlremy", Exact),
            ("https://www.twitch.tv/jlremy", "jlremy", Exact),
            ("JL Remy", "jlremy", Pareil),
            ("joueur du grenier", "joueur_du_grenier", Pareil),
            ("nova pixelo", "nova_pixel0", Pareil),
            ("pixelo", "nova_pixel0", Dedans),
            ("pixelo", "pixelo_", Pareil),
            ("JL Remmy", "jlremy", Proche),
            ("jlrmey", "jlremy", Proche),
            ("squezie", "squeezie", Proche),
            ("zeratr", "zerator_247", Proche),
            ("remy", "jlremy", Dedans),
            ("xqc_", "xqc_", Exact),
            ("_", "a_b", Dedans),
            ("", "jlremy", Autre),
            ("  ", "jlremy", Autre),
            ("é?", "jlremy", Autre),
            // Trop court, ou une autre première lettre : pas une faute de frappe.
            ("jlrr", "jlremy", Autre),
            ("gamers", "hamers", Autre),
        ] {
            assert_eq!(proximite(texte, nom), voulu, "{texte} / {nom}");
        }
    }

    /// « jl » montrait d'abord de grands lives sans rapport.
    #[test]
    fn les_lives_sans_rapport_ne_restent_que_faute_de_mieux() {
        let v = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let recus = v(&[
            "lynx_arcade",
            "xjl",
            "jlremy",
            "echo_sable",
            "nova_pixel",
            "jlcs2",
        ]);
        assert_eq!(classer("jl", recus, |_| ()), ["jlremy", "jlcs2", "xjl"]);
        let recus = v(&["nova_pixel", "echo_sable"]);
        assert_eq!(classer("qqq", recus.clone(), |l| l.to_owned()), recus);
        // La clé ne départage que des noms aussi proches.
        let recus = v(&["xjl", "jlb", "jla"]);
        assert_eq!(
            classer("jl", recus, |l| l.to_owned()),
            ["jla", "jlb", "xjl"]
        );
    }
}
