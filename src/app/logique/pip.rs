//! Plein écran et fenêtre flottante (PiP) du lecteur.
use crate::app::*;

impl VelkaApp {
    /// PiP : « punaise », gardé ou non au premier plan pour la durée de ce PiP.
    pub(in crate::app) fn basculer_punaise_pip(&mut self, ctx: &egui::Context) {
        self.pip_on_top = !self.pip_on_top;
        apply_on_top(ctx, self.pip_on_top);
    }

    pub(in crate::app) fn set_fullscreen(&mut self, ctx: &egui::Context, on: bool) {
        if on && self.pip {
            self.exit_pip(ctx);
        }
        if on {
            self.pip_wait = None; // plein écran redemandé pendant l'attente du PiP (macOS) : le PiP est abandonné
        }
        self.fullscreen = on;
        self.geometry_hold = Instant::now() + Duration::from_millis(1200);
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
        crate::procs::set_window_corners(!on);
    }

    pub(in crate::app) fn toggle_pip(&mut self, ctx: &egui::Context) {
        if self.pip {
            self.exit_pip(ctx);
        } else {
            self.enter_pip(ctx);
        }
    }

    pub(in crate::app) fn enter_pip(&mut self, ctx: &egui::Context) {
        self.pip_wait = None;
        // macOS : le plein écran (celui de l'appli comme celui du bouton vert) est un Bureau à part, quitté avec une
        // animation. Réduire la fenêtre pendant celle-ci la laisse dans ce Bureau, sur fond noir, impossible à déplacer :
        // on quitte d'abord le plein écran, et le PiP suit quand la fenêtre a fini de bouger (`tick_pip_wait`).
        if crate::cadre::MACOS
            && (self.fullscreen || ctx.input(|i| i.viewport().fullscreen == Some(true)))
        {
            if self.fullscreen {
                self.set_fullscreen(ctx, false);
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            let now = Instant::now();
            self.pip_wait = Some((now, egui::Vec2::ZERO, now));
            ctx.request_repaint();
            return;
        }
        let plein = self.fullscreen;
        if plein {
            self.set_fullscreen(ctx, false);
        }
        let (size, pos, monitor, maximized) = ctx.input(|i| {
            let v = i.viewport();
            (
                v.inner_rect.map(|r| r.size()),
                v.outer_rect.map(|r| r.min),
                v.monitor_size,
                v.maximized.unwrap_or(false),
            )
        });
        // Depuis le plein écran, ces mesures sont encore les siennes : la fenêtre en revient à celles d'avant (`track_window`).
        let zoom = ctx.zoom_factor();
        let avant = |v: Option<[f32; 2]>| v.map(|v| egui::Vec2::from(v) / zoom);
        let flottante = avant(self.settings.window_size).filter(|_| plein);
        self.pip_restore = match flottante {
            Some(s) => Some((s, avant(self.settings.window_pos).map(egui::Vec2::to_pos2))),
            None => size.map(|s| (s, pos)),
        };
        self.pip_was_maximized = if plein {
            self.settings.window_maximized
        } else {
            maximized
        };
        // Taille et position de la dernière fois, si elles sont encore raisonnables pour l'écran actuel.
        let pip_size = self
            .settings
            .pip_size
            .map(|s| egui::vec2(s[0].clamp(320.0, 3840.0), s[1].clamp(180.0, 2160.0)))
            .filter(|s| monitor.is_none_or(|m| s.x < m.x * 0.8 && s.y < m.y * 0.8))
            .unwrap_or(egui::vec2(480.0, 270.0));
        let saved_pos = self
            .settings
            .pip_pos
            .map(|p| egui::pos2(p[0], p[1]))
            .filter(|p| {
                monitor.is_some_and(|m| {
                    p.x > -m.x && p.x <= 2.0 * m.x - 100.0 && p.y > -m.y && p.y <= 2.0 * m.y - 100.0
                })
            });
        self.pip = true;
        // Le réglage « au format de la vidéo » attend que la nouvelle taille soit appliquée (sinon il part de l'ancienne).
        self.pip_fit_at = Instant::now();
        self.geometry_hold = Instant::now() + Duration::from_millis(1200);
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
        // macOS : le cadre natif reste (boutons ronds au-dessus de la vidéo) ; le retirer puis le remettre perdrait le
        // contenu pleine hauteur (voir `cadre`).
        if !crate::cadre::MACOS {
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
        }
        self.pip_on_top = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
            egui::WindowLevel::AlwaysOnTop,
        ));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
            320.0, 180.0,
        )));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(pip_size));
        if let Some(p) = saved_pos {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(p));
        } else if let Some(m) = monitor {
            // En bas à droite de l'écran où est la fenêtre, pas toujours le principal.
            let ppp = ctx.pixels_per_point();
            let fenetre = ctx.input(|i| i.viewport().outer_rect);
            let coin = coin_de_l_ecran(&crate::procs::monitor_rects(), fenetre.map(|r| r * ppp));
            let place = egui::vec2(
                (m.x - pip_size.x - 24.0).max(0.0),
                (m.y - pip_size.y - 64.0).max(0.0),
            );
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(coin / ppp + place));
        }
    }

    /// Option « Fenêtre PiP au format de la vidéo » : ajuste la hauteur (ou la largeur, au minimum) de la fenêtre au
    /// format du live. Vérifié deux fois par seconde, jamais pendant un déplacement ou un redimensionnement.
    pub(in crate::app) fn pip_fit_ratio(&mut self, ctx: &egui::Context) {
        if !self.settings.pip_fit
            || self.pip_fit_at.elapsed() < Duration::from_millis(500)
            || ctx.input(|i| i.pointer.any_down())
        {
            return;
        }
        self.pip_fit_at = Instant::now();
        let Some(p) = &self.player else { return };
        let num = |name: &str| {
            p.get_property(name)
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| *v > 0.0)
        };
        let (Some(vw), Some(vh)) = (num("dwidth"), num("dheight")) else {
            return;
        };
        let ratio = vw / vh;
        let cur = ctx.content_rect().size();
        if cur.x < 1.0
            || cur.y < 1.0
            || (cur.x / cur.y - ratio).abs() / ratio < super::lecteur::FORMAT_PROCHE
        {
            return;
        }
        let (mut w, mut h) = (cur.x, cur.x / ratio);
        if h < 180.0 {
            h = 180.0;
            w = h * ratio;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
            w.round(),
            h.round(),
        )));
    }

    pub(in crate::app) fn exit_pip(&mut self, ctx: &egui::Context) {
        if !self.pip {
            return;
        }
        self.pip = false;
        // Mémorise la mini-fenêtre telle que l'utilisateur l'a placée.
        let (size, pos) = ctx.input(|i| {
            let v = i.viewport();
            (v.inner_rect.map(|r| r.size()), v.outer_rect.map(|r| r.min))
        });
        // Rien n'est mémorisé si la fenêtre n'a pas changé de taille (le passage en PiP n'a pas eu lieu).
        let unchanged = size
            .zip(self.pip_restore.map(|(s, _)| s))
            .is_some_and(|(a, b)| (a.x - b.x).abs() < 2.0 && (a.y - b.y).abs() < 2.0);
        if let (Some(s), Some(p), false) = (size, pos, unchanged) {
            self.settings.pip_size = Some([s.x.round(), s.y.round()]);
            self.settings.pip_pos = Some([p.x.round(), p.y.round()]);
        }
        self.geometry_hold = Instant::now() + Duration::from_millis(1200);
        apply_on_top(ctx, self.settings.on_top);
        if crate::cadre::CADRE_SYSTEME && !crate::cadre::MACOS {
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
        }
        // Taille minimale normale (réduite sur un petit écran) : renvoyée à l'image suivante.
        self.min_size_sent = None;
        if let Some((size, pos)) = self.pip_restore.take() {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            if let Some(p) = pos {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(p));
            }
        }
        if std::mem::take(&mut self.pip_was_maximized) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
    }

    /// macOS : PiP demandé depuis le plein écran. Il est appliqué au moins 1 s après la demande de sortie (durée de
    /// l'animation du système, que winit ne signale pas : il annonce la sortie dès la demande) et quand la taille de la
    /// fenêtre n'a plus bougé depuis 0,3 s ; abandonné si le live est fermé, ou si le plein écran n'est toujours pas
    /// quitté au bout de 4 s.
    pub(in crate::app) fn tick_pip_wait(&mut self, ctx: &egui::Context) {
        const CALME: Duration = Duration::from_millis(300);
        const ANIMATION: Duration = Duration::from_millis(1000);
        let Some((start, last, changed)) = self.pip_wait else {
            return;
        };
        if self.view != View::Watch || self.watch.is_none() || self.pip {
            self.pip_wait = None;
            return;
        }
        let (fullscreen, size) = ctx.input(|i| {
            let v = i.viewport();
            (
                v.fullscreen.unwrap_or(false),
                v.inner_rect.map_or(last, |r| r.size()),
            )
        });
        let now = Instant::now();
        let changed = if (size - last).length() > 0.5 {
            now
        } else {
            changed
        };
        self.pip_wait = Some((start, size, changed));
        if !fullscreen
            && now.duration_since(changed) >= CALME
            && now.duration_since(start) >= ANIMATION
        {
            self.pip_wait = None;
            self.enter_pip(ctx);
        } else if now.duration_since(start) >= Duration::from_secs(4) {
            self.pip_wait = None;
            crate::logging::log(if fullscreen {
                "PiP abandonné : le plein écran n'a pas été quitté"
            } else {
                "PiP appliqué après 4 s d'attente de la fin du plein écran"
            });
            if !fullscreen {
                self.enter_pip(ctx);
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    pub(in crate::app) fn leave_immersive(&mut self, ctx: &egui::Context) {
        if self.fullscreen {
            self.set_fullscreen(ctx, false);
        }
        self.exit_pip(ctx);
    }
}

/// Coin haut gauche de l'écran qui contient le milieu de la fenêtre, en pixels. Écrans inconnus (Mac, Linux) : celui du principal.
fn coin_de_l_ecran(ecrans: &[(i32, i32, i32, i32)], fenetre: Option<egui::Rect>) -> egui::Pos2 {
    let coins = |&(g, h, d, b): &(i32, i32, i32, i32)| {
        let p = |x: i32, y: i32| egui::pos2(x as f32, y as f32);
        egui::Rect::from_min_max(p(g, h), p(d, b))
    };
    fenetre
        .and_then(|f| ecrans.iter().map(coins).find(|e| e.contains(f.center())))
        .map_or(egui::Pos2::ZERO, |e| e.min)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pip_sur_l_ecran_de_la_fenetre() {
        let ecrans = [(0, 0, 2560, 1440), (-1920, 359, 0, 1439)];
        let coin = |x: f32, y: f32| {
            let f = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(1440.0, 912.0));
            coin_de_l_ecran(&ecrans, Some(f))
        };
        assert_eq!(coin(-1700.0, 420.0), egui::pos2(-1920.0, 359.0));
        assert_eq!(coin(200.0, 120.0), egui::Pos2::ZERO);
        assert_eq!(coin_de_l_ecran(&[], None), egui::Pos2::ZERO);
    }
}
