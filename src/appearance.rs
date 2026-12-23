//! Présentation de l'interface : thèmes, blocs, helpers purs.
//!
//! Aucune règle métier ici : uniquement du rendu et des fonctions pures, testables sans fenêtre.

use crate::config::AppTheme;
use crate::crypto::Algorithm;
use crate::i18n::Translator;
use eframe::egui;
use egui::{Color32, Margin, RichText, Stroke};

/// Icône de fenêtre, embarquée dans le binaire pour rester disponible dans les archives publiées.
const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

/// Icône transmise au gestionnaire de fenêtres (barre des tâches, sélecteur Alt+Tab).
///
/// `None` si l'image embarquée ne se décode pas : l'application démarre alors avec l'icône par défaut du
/// système plutôt que d'échouer.
pub fn window_icon() -> Option<egui::IconData> {
    let image = image::load_from_memory(ICON_PNG).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    Some(egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    })
}

/// Même icône, chargée comme texture egui pour être affichée dans la barre supérieure.
pub fn icon_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let icon = window_icon()?;
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    Some(ctx.load_texture("icone_application", image, egui::TextureOptions::LINEAR))
}

/// Validité d'une clé pour l'algorithme choisi, à but **informatif** : elle ne conditionne jamais le
/// lancement d'une opération.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyStatus {
    Empty,
    Valid(usize),
    Invalid(usize),
}

/// Classe une clé selon sa longueur en octets UTF-8 et les bornes de l'algorithme choisi.
pub fn key_status(key: &str, algorithm: Algorithm) -> KeyStatus {
    let len = key.len();
    if len == 0 {
        KeyStatus::Empty
    } else if algorithm.key_length_ok(len) {
        KeyStatus::Valid(len)
    } else {
        KeyStatus::Invalid(len)
    }
}

/// Libellé de l'indicateur de clé, dans la langue active.
pub fn key_label(status: KeyStatus, translator: &Translator) -> String {
    match status {
        KeyStatus::Empty => translator.t("key.empty"),
        KeyStatus::Valid(len) => translator.t_args("key.valid", &[("len", &len.to_string())]),
        KeyStatus::Invalid(len) => translator.t_args("key.invalid", &[("len", &len.to_string())]),
    }
}

/// Pourcentage affiché par le contrôle de zoom.
pub fn zoom_label(factor: f32) -> String {
    format!("{} %", (factor * 100.0).round() as i32)
}

/// Teintes propres à l'outil, déclinées pour les deux thèmes.
pub struct Palette {
    pub accent: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub error: Color32,
    pub muted: Color32,
    pub surface: Color32,
    pub border: Color32,
    pub panel: Color32,
    pub extreme: Color32,
    pub faint: Color32,
}

/// Palette du thème demandé. Les teintes diffèrent entre thèmes pour rester lisibles sur fond sombre
/// comme sur fond clair.
pub fn palette(theme: AppTheme) -> Palette {
    match theme {
        AppTheme::Dark => Palette {
            accent: Color32::from_rgb(120, 170, 235),
            ok: Color32::from_rgb(95, 200, 130),
            warn: Color32::from_rgb(230, 180, 70),
            error: Color32::from_rgb(240, 110, 110),
            muted: Color32::from_rgb(150, 156, 166),
            surface: Color32::from_rgb(30, 33, 38),
            border: Color32::from_rgb(62, 67, 75),
            panel: Color32::from_rgb(23, 25, 29),
            extreme: Color32::from_rgb(18, 20, 23),
            faint: Color32::from_rgb(34, 37, 42),
        },
        AppTheme::Light => Palette {
            accent: Color32::from_rgb(35, 95, 170),
            ok: Color32::from_rgb(25, 125, 70),
            warn: Color32::from_rgb(150, 100, 10),
            error: Color32::from_rgb(185, 40, 40),
            muted: Color32::from_rgb(105, 110, 120),
            surface: Color32::from_rgb(248, 249, 251),
            border: Color32::from_rgb(208, 212, 219),
            panel: Color32::from_rgb(255, 255, 255),
            extreme: Color32::from_rgb(238, 240, 243),
            faint: Color32::from_rgb(242, 244, 247),
        },
    }
}

fn visuals(theme: AppTheme) -> egui::Visuals {
    let mut visuals = match theme {
        AppTheme::Dark => egui::Visuals::dark(),
        AppTheme::Light => egui::Visuals::light(),
    };
    let p = palette(theme);

    visuals.panel_fill = p.panel;
    visuals.window_fill = p.panel;
    visuals.extreme_bg_color = p.extreme;
    visuals.faint_bg_color = p.faint;
    visuals.selection.bg_fill = p.accent.gamma_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);

    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.rounding = egui::Rounding::same(6.0);
    }
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals
}

/// Installe les deux thèmes (même géométrie, couleurs distinctes) puis active celui demandé.
///
/// À appeler **une seule fois**, au démarrage : les `Visuals` des deux thèmes sont posés avant toute
/// bascule, sinon `set_theme` réafficherait les couleurs natives d'egui.
pub fn install(ctx: &egui::Context, theme: AppTheme) {
    for (target, source) in [
        (egui::Theme::Dark, AppTheme::Dark),
        (egui::Theme::Light, AppTheme::Light),
    ] {
        ctx.set_visuals_of(target, visuals(source));
    }

    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.interact_size.y = 24.0;
    });

    apply(ctx, theme);
}

/// Active un thème déjà installé par [`install`].
pub fn apply(ctx: &egui::Context, theme: AppTheme) {
    ctx.set_theme(match theme {
        AppTheme::Dark => egui::ThemePreference::Dark,
        AppTheme::Light => egui::ThemePreference::Light,
    });
}

/// Titre de bloc : capitales, graisse forte, couleur d'accent. Utilisé par les blocs du corps et par le
/// panneau « RÉSULTAT », pour que tous les titres aient exactement le même format.
pub fn title(ui: &mut egui::Ui, p: &Palette, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .strong()
            .size(13.0)
            .color(p.accent),
    );
}

/// Bloc titré : titre coloré, puis cadre arrondi de largeur pleine.
pub fn section<R>(
    ui: &mut egui::Ui,
    p: &Palette,
    heading: &str,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.add_space(10.0);
    title(ui, p, heading);

    egui::Frame::none()
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .rounding(8.0)
        .inner_margin(Margin::same(10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Pastille d'état : disque dessiné puis libellé coloré, rendus comme **un seul widget**.
///
/// Le disque est peint plutôt qu'écrit avec un caractère « ● » (absent de la police d'egui), et la
/// pastille n'utilise aucune mise en page imbriquée : elle conserve donc l'ordre point → texte même
/// lorsqu'elle est posée dans un conteneur aligné à droite.
pub fn pill(ui: &mut egui::Ui, color: Color32, text: &str, tooltip: Option<&str>) {
    const DOT: f32 = 10.0;
    const GAP: f32 = 6.0;

    let font = egui::FontId::proportional(12.0);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let height = galley.size().y.max(DOT);
    let size = egui::vec2(DOT + GAP + galley.size().x, height);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());

    let painter = ui.painter();
    painter.circle_filled(
        egui::pos2(rect.left() + DOT / 2.0, rect.center().y),
        4.0,
        color,
    );
    painter.galley(
        egui::pos2(
            rect.left() + DOT + GAP,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        color,
    );

    if let Some(tooltip) = tooltip {
        response.on_hover_text(tooltip);
    }
}

/// Place un groupe de contrôles à droite de la ligne, tout en le déclarant de gauche à droite.
///
/// egui ordonne la tabulation selon l'**ordre de création** des widgets. Les conteneurs alignés à droite
/// (`Layout::right_to_left`) créent donc leurs éléments à rebours de l'ordre visuel, et Tab les parcourt à
/// l'envers. Ici le groupe est créé normalement (gauche → droite) et simplement repoussé par un espace
/// dont la largeur est celle mesurée à la frame précédente : l'ordre de tabulation suit l'écran.
pub fn align_right<R>(
    ui: &mut egui::Ui,
    cache_id: egui::Id,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let cached = ui
        .data(|data| data.get_temp::<f32>(cache_id))
        .unwrap_or(0.0);
    let padding = (ui.available_width() - cached).max(0.0);
    ui.add_space(padding);

    let start_x = ui.cursor().min.x;
    let result = add(ui);
    let used = (ui.cursor().min.x - start_x).max(0.0);
    ui.data_mut(|data| data.insert_temp(cache_id, used));

    result
}

/// Bouton d'action dont l'inactivité est **visuelle** et non fonctionnelle.
///
/// Un bouton réellement désactivé (`add_enabled(false, …)`) reste inscrit dans la chaîne de tabulation :
/// egui lui donne le focus, puis le retire aussitôt, ce qui interrompt la navigation clavier. Ici le
/// bouton est toujours actif — donc toujours atteignable au Tab — mais son libellé est atténué et le clic
/// est ignoré tant que `active` est faux.
pub fn action(ui: &mut egui::Ui, label: &str, active: bool, tooltip: Option<&str>) -> bool {
    let text = if active {
        RichText::new(label)
    } else {
        RichText::new(label).weak()
    };
    let response = ui.add(egui::Button::new(text));
    let response = match tooltip {
        Some(tooltip) => response.on_hover_text(tooltip),
        None => response,
    };
    response.clicked() && active
}

/// Texte secondaire discret.
pub fn muted(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(11.0).weak());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cle_vide_puis_valide_puis_invalide() {
        let aes = Algorithm::Aes;
        assert_eq!(key_status("", aes), KeyStatus::Empty);
        assert_eq!(key_status("123456789012345", aes), KeyStatus::Invalid(15));
        assert_eq!(key_status("1234567890123456", aes), KeyStatus::Valid(16));
        assert_eq!(key_status("12345678901234567", aes), KeyStatus::Invalid(17));
        assert_eq!(
            key_status("123456789012345678901234", aes),
            KeyStatus::Valid(24)
        );
        assert_eq!(
            key_status("12345678901234567890123456789012", aes),
            KeyStatus::Valid(32)
        );
        assert_eq!(
            key_status("123456789012345678901234567890123", aes),
            KeyStatus::Invalid(33)
        );
    }

    #[test]
    fn validite_de_cle_par_algorithme() {
        // 16 octets : valide pour AES et Blowfish, invalide pour DES, DESede et RC2 ? valide pour RC2 aussi.
        assert_eq!(
            key_status("1234567890123456", Algorithm::Aes),
            KeyStatus::Valid(16)
        );
        assert_eq!(
            key_status("1234567890123456", Algorithm::Blowfish),
            KeyStatus::Valid(16)
        );
        assert_eq!(
            key_status("1234567890123456", Algorithm::Des),
            KeyStatus::Invalid(16)
        );
        assert_eq!(
            key_status("1234567890123456", Algorithm::Desede),
            KeyStatus::Invalid(16)
        );
        assert_eq!(
            key_status("1234567890123456", Algorithm::Rc2),
            KeyStatus::Valid(16)
        );
        // Bornes (Blowfish : 4 à 56 octets pour le moteur interne).
        assert_eq!(key_status("a", Algorithm::Blowfish), KeyStatus::Invalid(1));
        assert_eq!(key_status("1234", Algorithm::Blowfish), KeyStatus::Valid(4));
        assert_eq!(
            key_status(&"x".repeat(56), Algorithm::Blowfish),
            KeyStatus::Valid(56)
        );
        assert_eq!(
            key_status(&"x".repeat(57), Algorithm::Blowfish),
            KeyStatus::Invalid(57)
        );
        assert_eq!(key_status("12345", Algorithm::Rc2), KeyStatus::Valid(5));
        assert_eq!(key_status("1234", Algorithm::Rc2), KeyStatus::Invalid(4));
        assert_eq!(
            key_status(&"x".repeat(128), Algorithm::Rc2),
            KeyStatus::Valid(128)
        );
        assert_eq!(
            key_status(&"x".repeat(129), Algorithm::Rc2),
            KeyStatus::Invalid(129)
        );
        assert_eq!(key_status("12345678", Algorithm::Des), KeyStatus::Valid(8));
        assert_eq!(
            key_status("123456789012345678901234", Algorithm::Desede),
            KeyStatus::Valid(24)
        );
    }

    #[test]
    fn cle_accents_comptee_en_octets_utf8() {
        // « éééééééé » = 8 caractères, 16 octets : la clé est valide pour AES-128.
        let key = "éééééééé";
        assert_eq!(key.chars().count(), 8);
        assert_eq!(key.len(), 16);
        assert_eq!(key_status(key, Algorithm::Aes), KeyStatus::Valid(16));
    }

    #[test]
    fn libelles_de_cle() {
        use crate::i18n::Language;
        let fr = Translator::new(Language::Fr);
        assert_eq!(key_label(KeyStatus::Empty, &fr), "clé vide");
        assert_eq!(key_label(KeyStatus::Valid(24), &fr), "24 octets — OK");
        assert_eq!(
            key_label(KeyStatus::Invalid(18), &fr),
            "18 octets — taille invalide"
        );

        let en = Translator::new(Language::En);
        assert_eq!(key_label(KeyStatus::Empty, &en), "empty key");
        assert_eq!(key_label(KeyStatus::Valid(24), &en), "24 bytes — OK");
        assert_eq!(
            key_label(KeyStatus::Invalid(18), &en),
            "18 bytes — invalid length"
        );
    }

    #[test]
    fn pourcentage_de_zoom() {
        assert_eq!(zoom_label(0.2), "20 %");
        assert_eq!(zoom_label(1.0), "100 %");
        assert_eq!(zoom_label(1.34), "134 %");
        assert_eq!(zoom_label(4.999), "500 %");
    }

    #[test]
    fn icone_embarquee_decodable() {
        let icon = window_icon().expect("l'icône embarquée doit se décoder");
        assert_eq!(icon.width, 512);
        assert_eq!(icon.height, 512);
        assert_eq!(icon.rgba.len(), (512 * 512 * 4) as usize);
        // Le centre est opaque : l'icône ne doit pas être une image entièrement transparente.
        let center = ((512 / 2) * 512 + 512 / 2) * 4;
        assert_eq!(icon.rgba[center + 3], 255);
        // Le coin est arrondi, donc transparent.
        assert_eq!(icon.rgba[3], 0);
    }

    #[test]
    fn palettes_distinctes_et_lisibles() {
        let dark = palette(AppTheme::Dark);
        let light = palette(AppTheme::Light);

        assert_ne!(dark.accent, light.accent);
        assert_ne!(dark.panel, light.panel);
        assert_ne!(dark.ok, dark.error);
        assert_ne!(light.ok, light.error);

        // Les fonds doivent rester franchement sombres ou clairs, sinon les textes contrastés mentent.
        assert!(dark.panel.r() < 64 && dark.panel.g() < 64 && dark.panel.b() < 64);
        assert!(light.panel.r() > 192 && light.panel.g() > 192 && light.panel.b() > 192);
    }
}
