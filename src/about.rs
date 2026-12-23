//! Fenêtre « À propos » : rendu egui pur, sans réseau ni état global. Les clics sont retournés sous
//! forme d'intentions que `MuleApp` traite.

use crate::appearance::{self, Palette};
use crate::i18n::Translator;
use crate::update::{UpdateError, UpdateOutcome, REPO_URL};
use eframe::egui;
use egui::{Align2, RichText};

/// Intention émise par un clic dans la fenêtre.
pub enum AboutAction {
    /// Lancer une vérification de version (fil de travail côté appelant).
    CheckUpdates,
    /// Ouvrir une URL dans le navigateur par défaut.
    OpenUrl(String),
}

/// État affiché par la fenêtre, emprunté à `MuleApp`.
pub struct AboutView<'a> {
    pub open: &'a mut bool,
    pub current_version: &'a str,
    pub checking: bool,
    pub result: Option<&'a Result<UpdateOutcome, UpdateError>>,
    pub link_error: Option<&'a str>,
    pub translator: &'a Translator,
    pub palette: &'a Palette,
}

/// Affiche la fenêtre si `view.open` est vrai. Retourne les intentions (au plus une par clic) ; la
/// fermeture met `view.open` à `false`.
pub fn show(ctx: &egui::Context, view: AboutView<'_>) -> Vec<AboutAction> {
    let mut actions = Vec::new();
    if !*view.open {
        return actions;
    }
    let t = view.translator;
    let palette = view.palette;
    let mut open = true;
    let mut close_clicked = false;

    egui::Window::new(t.t("about.title"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, -40.0])
        .show(ctx, |ui| {
            ui.set_min_width(360.0);
            ui.label(RichText::new("encrypt-decryptR").strong().size(16.0));
            ui.label(t.t_args("about.version", &[("version", view.current_version)]));
            ui.label(t.t("about.license"));
            ui.add_space(4.0);

            let repo_label = "github.com/LudovicLeBris/encrypt-decryptR";
            let repo_tip = t.t("about.repository_tooltip");
            if ui
                .hyperlink_to(repo_label, REPO_URL)
                .on_hover_text(repo_tip)
                .clicked()
            {
                actions.push(AboutAction::OpenUrl(REPO_URL.to_string()));
            }

            ui.separator();

            let check_label = if view.checking {
                t.t("about.checking")
            } else {
                t.t("about.check_updates")
            };
            if appearance::action(ui, &check_label, !view.checking, None) {
                actions.push(AboutAction::CheckUpdates);
            }

            if let Some(result) = view.result {
                ui.add_space(6.0);
                match result {
                    Ok(UpdateOutcome::UpToDate(version)) => {
                        appearance::muted(
                            ui,
                            &t.t_args("about.up_to_date", &[("version", &version.to_string())]),
                        );
                    }
                    Ok(UpdateOutcome::Newer { version, url }) => {
                        ui.label(
                            RichText::new(
                                t.t_args("about.newer", &[("version", &version.to_string())]),
                            )
                            .color(palette.ok),
                        );
                        if appearance::action(ui, &t.t("about.open_release"), true, None) {
                            actions.push(AboutAction::OpenUrl(url.clone()));
                        }
                    }
                    Err(error) => {
                        egui::Frame::none()
                            .fill(palette.surface)
                            .stroke(egui::Stroke::new(1.0_f32, palette.error))
                            .rounding(6.0)
                            .inner_margin(egui::Margin::same(8.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new(t.error(error)).color(palette.error));
                            });
                    }
                }
            }

            if let Some(key) = view.link_error {
                ui.add_space(4.0);
                ui.label(RichText::new(t.t(key)).color(palette.error));
            }

            ui.add_space(6.0);
            ui.separator();
            if appearance::action(ui, &t.t("about.close"), true, None) {
                close_clicked = true;
            }
        });

    *view.open = open && !close_clicked;
    actions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Language;
    use crate::update::Version;

    fn run(
        language: Language,
        result: Option<&Result<UpdateOutcome, UpdateError>>,
        checking: bool,
    ) -> Vec<AboutAction> {
        let translator = Translator::new(language);
        let palette = appearance::palette(crate::config::AppTheme::Dark);
        let mut open = true;
        let ctx = egui::Context::default();
        let mut actions = Vec::new();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            actions = show(
                ctx,
                AboutView {
                    open: &mut open,
                    current_version: "0.4.0",
                    checking,
                    result,
                    link_error: None,
                    translator: &translator,
                    palette: &palette,
                },
            );
        });
        assert!(open || actions.is_empty());
        actions
    }

    #[test]
    fn rendu_des_trois_etats_dans_les_deux_langues() {
        let up_to_date = Ok(UpdateOutcome::UpToDate(Version::parse("0.4.0").unwrap()));
        let newer = Ok(UpdateOutcome::Newer {
            version: Version::parse("0.4.1").unwrap(),
            url: "https://example.org/release".to_string(),
        });
        let failure = Err(UpdateError::Timeout(8));
        for language in Language::ALL {
            run(language, None, false);
            run(language, None, true);
            run(language, Some(&up_to_date), false);
            run(language, Some(&newer), false);
            run(language, Some(&failure), false);
        }
    }

    #[test]
    fn fenetre_fermee_ne_rend_rien() {
        let translator = Translator::new(Language::Fr);
        let palette = appearance::palette(crate::config::AppTheme::Dark);
        let mut open = false;
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let actions = show(
                ctx,
                AboutView {
                    open: &mut open,
                    current_version: "0.4.0",
                    checking: false,
                    result: None,
                    link_error: None,
                    translator: &translator,
                    palette: &palette,
                },
            );
            assert!(actions.is_empty());
        });
    }
}
