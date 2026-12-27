//! Enregistrements (réglages, historique, reprises de VOD) écrits hors du fil de l'interface : `write_atomic` attend le disque
//! (`sync_all`), et la fenêtre attendait avec lui.
//!
//! Un seul fil écrit à la fois. Un enregistrement encore en attente est remplacé par le suivant du même nom : le dernier état demandé
//! est toujours celui du disque.
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

type Ecriture = Box<dyn FnOnce() + Send>;

struct Etat {
    attente: Vec<(&'static str, Ecriture)>,
    en_cours: bool,
}

static ETAT: Mutex<Etat> = Mutex::new(Etat {
    attente: Vec::new(),
    en_cours: false,
});
static FINI: Condvar = Condvar::new();

fn etat() -> MutexGuard<'static, Etat> {
    ETAT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Écrit `quoi` en arrière-plan ; remplace l'écriture du même nom qui n'a pas encore commencé.
pub fn ecrire(quoi: &'static str, f: impl FnOnce() + Send + 'static) {
    let mut e = etat();
    e.attente.retain(|(q, _)| *q != quoi);
    e.attente.push((quoi, Box::new(f)));
    if !std::mem::replace(&mut e.en_cours, true) {
        drop(e);
        crate::fils::lancer(vider);
    }
}

fn vider() {
    loop {
        let mut e = etat();
        if e.attente.is_empty() {
            e.en_cours = false;
            FINI.notify_all();
            return;
        }
        let (_, f) = e.attente.remove(0);
        drop(e);
        // Panique (version de développement) : les écritures suivantes se font quand même.
        let _ = catch_unwind(AssertUnwindSafe(f));
    }
}

/// À la fermeture : attend que tout soit sur le disque, `duree` au plus. Faux : trop long.
pub fn finir(duree: Duration) -> bool {
    let (_e, attente) = FINI
        .wait_timeout_while(etat(), duree, |e| e.en_cours)
        .unwrap_or_else(|e| e.into_inner());
    !attente.timed_out()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Rien ne se perd, l'ordre est gardé, et ce qui attendait encore est remplacé.
    #[test]
    fn la_derniere_demande_gagne() {
        let vus = Arc::new(Mutex::new(Vec::new()));
        let noter = |n: u32| {
            let vus = vus.clone();
            move || vus.lock().unwrap().push(n)
        };
        let (ouvrir, porte) = std::sync::mpsc::channel::<()>();
        // Occupe le fil d'écriture : les suivantes attendent.
        ecrire("essai-porte", move || {
            let _ = porte.recv();
        });
        for n in 1..=5 {
            ecrire("essai-a", noter(n));
        }
        ecrire("essai-b", noter(100));
        ouvrir.send(()).unwrap();
        assert!(finir(Duration::from_secs(10)));
        assert_eq!(*vus.lock().unwrap(), [5, 100]);
        // Une écriture qui panique n'arrête pas les autres.
        ecrire("essai-panique", || panic!("exprès"));
        ecrire("essai-a", noter(6));
        assert!(finir(Duration::from_secs(10)));
        assert_eq!(vus.lock().unwrap().last(), Some(&6));
    }
}
