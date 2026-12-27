//! Fils de travail réutilisés pour les tâches courtes (réseau, disque). Un fil créé pour chaque demande coûtait de la mémoire jamais
//! rendue : le pilote NVIDIA en garde à chaque nouveau fil d'un programme qui dessine en OpenGL (70 à 80 Mo par heure au repos,
//! mesuré le 23/12/2026).
//!
//! Une tâche prend un fil libre, ou un nouveau s'ils travaillent tous : une demande lente n'en retarde aucune autre.
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

type Tache = Box<dyn FnOnce() + Send>;

/// Fils libres gardés ; ceux d'une pointe s'arrêtent ensuite.
const GARDES: usize = 16;

struct File {
    taches: Vec<Tache>,
    libres: usize,
}

static FILE: Mutex<File> = Mutex::new(File {
    taches: Vec::new(),
    libres: 0,
});
static REVEIL: Condvar = Condvar::new();

fn file() -> MutexGuard<'static, File> {
    FILE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Lance `f` en arrière-plan, tout de suite.
pub fn lancer<T>(f: impl FnOnce() -> T + Send + 'static) {
    let tache: Tache = Box::new(move || drop(f()));
    let mut q = file();
    if q.libres > q.taches.len() {
        q.taches.push(tache);
        drop(q);
        REVEIL.notify_one();
        return;
    }
    drop(q);
    #[allow(clippy::disallowed_methods)] // le seul endroit qui en crée
    std::thread::spawn(move || travailler(tache));
}

fn travailler(mut tache: Tache) {
    loop {
        // Version de développement seulement (la version publiée s'arrête à la première panique) : `crash` l'a écrite, le fil resservira.
        let _ = catch_unwind(AssertUnwindSafe(tache));
        let mut q = file();
        if q.libres >= GARDES {
            return;
        }
        q.libres += 1;
        tache = loop {
            if let Some(t) = q.taches.pop() {
                q.libres -= 1;
                break t;
            }
            q = REVEIL.wait(q).unwrap_or_else(|e| e.into_inner());
        };
    }
}

/// `f` sur chaque élément, en même temps ; résultats dans l'ordre, sans ceux qui ont paniqué. Le premier travaille sur ce fil.
pub fn ensemble<T: Send + 'static, R: Send + 'static>(
    elements: impl IntoIterator<Item = T>,
    f: impl Fn(T) -> R + Send + Sync + 'static,
) -> Vec<R> {
    let f = Arc::new(f);
    let mut elements = elements.into_iter();
    let Some(premier) = elements.next() else {
        return Vec::new();
    };
    let attendus: Vec<_> = elements
        .map(|x| {
            let (tx, rx) = channel();
            let f = f.clone();
            lancer(move || tx.send(f(x)));
            rx
        })
        .collect();
    let ici = catch_unwind(AssertUnwindSafe(|| f(premier))).ok();
    ici.into_iter()
        .chain(attendus.into_iter().filter_map(|rx| rx.recv().ok()))
        .collect()
}

/// `f` en arrière-plan, attendu `duree` au plus. Erreur : trop long, ou panique.
pub fn attendre<R: Send + 'static>(
    duree: Duration,
    f: impl FnOnce() -> R + Send + 'static,
) -> Result<R, RecvTimeoutError> {
    let (tx, rx) = channel();
    lancer(move || tx.send(f()));
    rx.recv_timeout(duree)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::time::Instant;

    fn ici() -> String {
        format!("{:?}", std::thread::current().id())
    }

    #[test]
    fn les_fils_resservent() {
        let attente = Duration::from_secs(5);
        let vus: HashSet<String> = (0..200)
            .filter_map(|_| attendre(attente, ici).ok())
            .collect();
        // D'autres tests s'en servent en même temps : quelques fils, pas deux cents.
        assert!(vus.len() <= GARDES + 8, "{}", vus.len());
    }

    #[test]
    fn une_tache_lente_ne_retarde_pas_les_autres() {
        for _ in 0..GARDES + 4 {
            lancer(|| std::thread::sleep(Duration::from_millis(800)));
        }
        let t = Instant::now();
        assert_eq!(attendre(Duration::from_secs(5), || 7), Ok(7));
        assert!(t.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn ensemble_garde_l_ordre() {
        let r = ensemble(0..20u64, |x| {
            std::thread::sleep(Duration::from_millis(20 - x));
            x * 2
        });
        assert_eq!(r, (0..20).map(|x| x * 2).collect::<Vec<_>>());
        assert!(ensemble(Vec::<u8>::new(), |x| x).is_empty());
    }

    #[test]
    fn trop_long() {
        let r = attendre(Duration::from_millis(20), || {
            std::thread::sleep(Duration::from_millis(400))
        });
        assert_eq!(r, Err(RecvTimeoutError::Timeout));
    }
}
