//! Message épinglé et étiquettes du live, pour le chat ouvert : redemandés de temps en temps, dans un fil.
use crate::app::*;

/// Chat montré ; chat fermé, seules les étiquettes du live servent encore.
const RYTHME: Duration = Duration::from_secs(30);
const CHAT_FERME: Duration = Duration::from_secs(120);
/// Au bout de tant d'échecs de suite, plus rien ne s'affiche ; les demandes s'espacent alors.
const ECHECS: u8 = 3;
const APRES_ECHECS: Duration = Duration::from_secs(600);

impl VelkaApp {
    fn rythme_de_l_epingle(&self) -> Duration {
        if self.autour_echecs >= ECHECS {
            APRES_ECHECS
        } else if self.watch.is_some() && !self.chat_montre() {
            CHAT_FERME
        } else {
            RYTHME
        }
    }

    pub(in crate::app) fn tick_autour_du_chat(&mut self, ctx: &egui::Context) {
        let Some(login) = self.chat_login().map(str::to_owned) else {
            return;
        };
        let epoch = self.chat_epoch;
        if let Some((_, quand)) = self.autour_req.filter(|(e, _)| *e == epoch) {
            let reste = self.rythme_de_l_epingle().saturating_sub(quand.elapsed());
            if !reste.is_zero() {
                ctx.request_repaint_after(reste);
                return;
            }
        }
        self.autour_req = Some((epoch, Instant::now()));
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::fils::lancer(move || {
            let _ = tx.send(Msg::AutourDuChat(
                epoch,
                twitch::fetch_autour_du_chat(&login),
            ));
            ctx.request_repaint();
        });
    }

    /// Une demande ratée ne change rien à l'écran ; plusieurs de suite retirent ce qui n'est plus sûr. Le chat, lui, continue.
    pub(in crate::app) fn recevoir_autour_du_chat(&mut self, recu: Option<twitch::AutourDuChat>) {
        if let Some(x) = recu {
            self.autour_echecs = 0;
            self.chat.epingler(x.epingle);
            self.chat.etiquettes = x.etiquettes;
            return;
        }
        self.autour_echecs = self.autour_echecs.saturating_add(1);
        if self.autour_echecs == ECHECS {
            crate::logging::log(
                "Message épinglé indisponible : Twitch ne répond pas, ou autrement",
            );
            self.chat.epingler(None);
            self.chat.etiquettes.clear();
        }
    }
}
