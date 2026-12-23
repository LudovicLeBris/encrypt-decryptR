// Application purement graphique : sans cet attribut, Windows ouvre une console à côté de la fenêtre,
// y compris pour un binaire de développement. La sortie standard reste visible quand l'exécutable est
// lancé depuis un terminal (les handles sont hérités).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod about;
mod appearance;
mod config;
mod crypto;
mod engine;
mod i18n;
mod jar;
mod update;

#[cfg(test)]
mod integration_tests;

use about::{AboutAction, AboutView};
use appearance::{KeyStatus, Palette};
use config::{AppTheme, Config, ConfigError, EngineKind, WindowGeometry};
use crypto::{Algorithm, CipherMode, Operation};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use egui_file_dialog::FileDialog;
use engine::{Engine, EngineError, Request};
use i18n::{Language, Localizable, Translator};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use update::{UpdateError, UpdateOutcome};

const DEFAULT_SIZE: [f32; 2] = [780.0, 900.0];
const MIN_SIZE: [f32; 2] = [600.0, 560.0];
/// Délai minimal entre deux écritures déclenchées par un redimensionnement.
const GEOMETRY_SAVE_INTERVAL: Duration = Duration::from_secs(3);
/// Durée pendant laquelle le bouton de copie affiche « Copié ».
const COPY_FEEDBACK: Duration = Duration::from_millis(1500);
/// Part de la hauteur disponible occupée par la zone Résultat au premier affichage.
const DEFAULT_RESULT_RATIO: f32 = 0.34;
/// Bornes de cette part : en deçà le résultat devient illisible, au-delà les paramètres disparaissent.
const MIN_RESULT_RATIO: f32 = 0.15;
const MAX_RESULT_RATIO: f32 = 0.75;
/// Hauteur de la poignée de redimensionnement entre les deux zones.
const RESULT_HANDLE: f32 = 8.0;
/// Plancher de la zone Résultat : en dessous, elle ne sert plus à rien.
const MIN_RESULT_HEIGHT: f32 = 120.0;

fn main() -> eframe::Result<()> {
    let (config, warning) = config::load();

    let mut viewport = egui::ViewportBuilder::default()
        // Identité de l'application : nomme la fenêtre dans le sélecteur de tâches (WM_CLASS sous X11,
        // `app_id` sous Wayland) et permet à un fichier .desktop de s'y rattacher.
        .with_app_id("encrypt-decryptR")
        .with_inner_size(
            config
                .window
                .map(|g| [g.width, g.height])
                .unwrap_or(DEFAULT_SIZE),
        )
        .with_min_inner_size(MIN_SIZE);
    if let Some(icon) = appearance::window_icon() {
        viewport = viewport.with_icon(icon);
    }
    if let Some(geometry) = config.window {
        if let (Some(x), Some(y)) = (geometry.x, geometry.y) {
            viewport = viewport.with_position([x, y]);
        }
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let theme = config.theme;
    let zoom = config.zoom;

    eframe::run_native(
        "encrypt-decryptR",
        options,
        Box::new(move |cc| {
            appearance::install(&cc.egui_ctx, theme);
            cc.egui_ctx.set_zoom_factor(zoom);
            let mut app = MuleApp::new(config, warning);
            app.icon = appearance::icon_texture(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}

/// Opération en cours d'exécution dans un fil de travail.
struct OperationJob {
    operation: Operation,
    wrap: bool,
    rx: Receiver<Result<String, EngineError>>,
}

/// Vérification de la JVM et du JAR en cours dans un fil de travail.
struct VerificationJob {
    rx: Receiver<(Option<PathBuf>, Result<String, EngineError>)>,
}

/// Vérification de version en cours dans un fil de travail.
struct UpdateJob {
    rx: Receiver<Result<UpdateOutcome, UpdateError>>,
}

/// État affiché par la fenêtre « À propos » pendant la vérification de version.
enum UpdateUiState {
    Checking,
    Done(Result<UpdateOutcome, UpdateError>),
}

/// Erreur affichée dans l'interface. Conservée sous forme typée pour être retraduite à chaque rendu
/// (un changement de langue réaffiche le message dans la nouvelle langue).
enum UiError {
    Engine(EngineError),
    OperationInterrupted,
}

impl Localizable for UiError {
    fn key(&self) -> &'static str {
        match self {
            Self::Engine(error) => error.key(),
            Self::OperationInterrupted => "error.ui.operation_interrupted",
        }
    }

    fn params(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::Engine(error) => error.params(),
            Self::OperationInterrupted => Vec::new(),
        }
    }

    fn detail(&self) -> Option<&str> {
        match self {
            Self::Engine(error) => error.detail(),
            Self::OperationInterrupted => None,
        }
    }
}

struct MuleApp {
    operation: Operation,
    algorithm: Algorithm,
    mode: CipherMode,
    use_random_iv: bool,
    wrap_mule_syntax: bool,
    show_key: bool,
    key: String,
    input: String,
    output: String,
    error: Option<UiError>,

    engine: Engine,
    /// Vrai seulement après une vérification réussie du JAR et de la JVM.
    verified: bool,
    verification: Option<Result<String, EngineError>>,
    operation_job: Option<OperationJob>,
    verification_job: Option<VerificationJob>,
    config_warning: Option<ConfigError>,
    dialog: FileDialog,

    translator: Translator,
    /// Fenêtre « À propos » ouverte et état de la vérification de version (non persistés).
    about_open: bool,
    update_job: Option<UpdateJob>,
    update_result: Option<UpdateUiState>,
    link_error: Option<&'static str>,
    theme: AppTheme,
    zoom: f32,
    /// Dernière géométrie observée : mémorisée en continu, écrite seulement à la demande de fermeture.
    geometry: Option<WindowGeometry>,
    geometry_saved: bool,
    last_persist: Option<Instant>,
    jar_details_open: bool,
    copied_at: Option<Instant>,
    paste_requested: bool,
    icon: Option<egui::TextureHandle>,
    /// Part de la hauteur disponible occupée par la zone Résultat (0,15 à 0,75).
    result_ratio: f32,
    /// Hauteur de contenu mesurée des paramètres à la frame précédente.
    params_content_height: f32,
}

impl MuleApp {
    fn new(config: Config, warning: Option<ConfigError>) -> Self {
        let engine = Engine {
            kind: config.engine,
            jar_path: config.jar_path.clone(),
            java: None,
        };
        let translator = Translator::new(config.language);

        let mut app = Self {
            operation: Operation::Encrypt,
            algorithm: Algorithm::Aes,
            mode: CipherMode::Cbc,
            use_random_iv: config.use_random_iv,
            wrap_mule_syntax: config.wrap_mule_syntax,
            show_key: false,
            key: String::new(),
            input: String::new(),
            output: String::new(),
            error: None,
            engine,
            verified: false,
            verification: None,
            operation_job: None,
            verification_job: None,
            config_warning: warning,
            dialog: build_dialog(config.jar_path.as_deref(), config.language),
            translator,
            about_open: false,
            update_job: None,
            update_result: None,
            link_error: None,
            theme: config.theme,
            zoom: config.zoom,
            geometry: config.window,
            geometry_saved: false,
            last_persist: None,
            jar_details_open: true,
            copied_at: None,
            paste_requested: false,
            icon: None,
            result_ratio: DEFAULT_RESULT_RATIO,
            params_content_height: 0.0,
        };

        // Le mode JAR mémorisé est vérifié dès le lancement : l'utilisateur retrouve un état à jour sans
        // avoir à cliquer, et ne peut pas lancer une opération sur un environnement cassé.
        if app.engine.kind == EngineKind::Jar
            && engine::jar_is_usable(app.engine.jar_path.as_deref())
        {
            app.start_verification();
        }

        app
    }

    fn busy(&self) -> bool {
        self.operation_job.is_some() || self.verification_job.is_some()
    }

    /// Texte de la clé `key` dans la langue active.
    fn t(&self, key: &str) -> String {
        self.translator.t(key)
    }

    /// Texte paramétré `{nom}` dans la langue active.
    fn t_args(&self, key: &str, args: &[(&str, &str)]) -> String {
        self.translator.t_args(key, args)
    }

    /// Ouvre la fenêtre « À propos » dans un état neutre (aucune vérification lancée).
    fn open_about(&mut self) {
        self.about_open = true;
        self.update_result = None;
        self.link_error = None;
    }

    /// Ferme la fenêtre « À propos » et oublie une vérification en cours ou son résultat.
    fn close_about(&mut self) {
        self.about_open = false;
        self.update_job = None;
        self.update_result = None;
        self.link_error = None;
    }

    /// Lance la vérification de version dans un fil de travail, sans bloquer l'interface.
    fn start_update_check(&mut self) {
        if self.update_job.is_some() {
            return;
        }
        let current = update::Version::parse(env!("CARGO_PKG_VERSION"))
            .expect("la version du paquet doit être au format X.Y.Z");
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(update::check_for_update(&current));
        });
        self.update_result = Some(UpdateUiState::Checking);
        self.link_error = None;
        self.update_job = Some(UpdateJob { rx });
    }

    /// Bascule la langue à chaud : l'interface est retraduite au rendu suivant, le sélecteur de fichier
    /// est reconstruit avec son titre et son filtre dans la nouvelle langue, le choix est mémorisé.
    fn set_language(&mut self, language: Language) {
        if language == self.translator.language() {
            return;
        }
        self.translator.set_language(language);
        self.dialog = build_dialog(self.engine.jar_path.as_deref(), language);
        self.persist();
    }

    /// L'opération peut-elle démarrer maintenant ?
    fn can_run(&self) -> bool {
        let jar_ready = self.engine.kind == EngineKind::Native || self.verified;
        !self.busy() && jar_ready
    }

    /// Réglages persistés : moteur, chemin du JAR, thème, zoom et géométrie de fenêtre.
    fn persist(&mut self) {
        let config = Config {
            version: config::CONFIG_VERSION,
            engine: self.engine.kind,
            jar_path: self.engine.jar_path.clone(),
            theme: self.theme,
            zoom: self.zoom,
            window: self.geometry,
            wrap_mule_syntax: self.wrap_mule_syntax,
            use_random_iv: self.use_random_iv,
            language: self.translator.language(),
        };
        self.last_persist = Some(Instant::now());
        if let Err(err) = config::save(&config) {
            self.config_warning = Some(err);
        }
    }

    fn set_jar(&mut self, path: PathBuf) {
        // Le sélecteur de fichier rend un chemin canonique (`\\?\C:\…` sous Windows), que Java ne sait
        // pas lire dans un classpath : on le ramène à une forme normale.
        self.engine.jar_path = Some(jar::normalize_jar_path(&path));
        self.engine.java = None;
        self.verified = false;
        self.verification = None;
        self.persist();
        self.start_verification();
    }

    fn start_verification(&mut self) {
        if self.engine.jar_path.is_none() {
            return;
        }

        let (tx, rx) = mpsc::channel();
        let mut engine = self.engine.clone();
        std::thread::spawn(move || {
            let result = engine.verify();
            let _ = tx.send((engine.java, result));
        });

        self.verification = None;
        self.jar_details_open = true;
        self.verification_job = Some(VerificationJob { rx });
    }

    fn start_operation(&mut self) {
        let request = Request {
            operation: self.operation,
            algorithm: self.algorithm,
            mode: self.mode,
            key: self.key.clone(),
            input: self.input.clone(),
            use_random_iv: self.use_random_iv,
        };
        let engine = self.engine.clone();
        let (tx, rx) = mpsc::channel();

        std::thread::spawn(move || {
            let _ = tx.send(engine.process(&request));
        });

        self.error = None;
        self.operation_job = Some(OperationJob {
            operation: self.operation,
            wrap: self.wrap_mule_syntax,
            rx,
        });
    }

    fn copy_output(&mut self, ctx: &egui::Context) {
        if self.output.is_empty() {
            return;
        }
        ctx.copy_text(self.output.clone());
        self.copied_at = Some(Instant::now());
    }

    fn poll_jobs(&mut self, ctx: &egui::Context) {
        if let Some(job) = self.operation_job.take() {
            match job.rx.try_recv() {
                Ok(Ok(value)) => {
                    self.output = engine::wrap_for_display(job.operation, job.wrap, &value);
                    self.error = None;
                }
                Ok(Err(err)) => {
                    self.error = Some(UiError::Engine(err));
                    self.output.clear();
                }
                Err(TryRecvError::Empty) => {
                    self.operation_job = Some(job);
                    ctx.request_repaint_after(Duration::from_millis(50));
                }
                Err(TryRecvError::Disconnected) => {
                    self.error = Some(UiError::OperationInterrupted);
                    self.output.clear();
                }
            }
        }

        if let Some(job) = self.verification_job.take() {
            match job.rx.try_recv() {
                Ok((java, Ok(version))) => {
                    self.engine.java = java;
                    self.verified = true;
                    self.jar_details_open = false;
                    self.verification = Some(Ok(version));
                }
                Ok((java, Err(err))) => {
                    self.engine.java = java;
                    self.verified = false;
                    self.verification = Some(Err(err));
                }
                Err(TryRecvError::Empty) => {
                    self.verification_job = Some(job);
                    ctx.request_repaint_after(Duration::from_millis(50));
                }
                Err(TryRecvError::Disconnected) => {
                    self.verified = false;
                    self.verification = Some(Err(EngineError::VerificationInterrupted));
                }
            }
        }

        if let Some(job) = self.update_job.take() {
            match job.rx.try_recv() {
                Ok(result) => self.update_result = Some(UpdateUiState::Done(result)),
                Err(TryRecvError::Empty) => {
                    self.update_job = Some(job);
                    ctx.request_repaint_after(Duration::from_millis(50));
                }
                Err(TryRecvError::Disconnected) => {
                    self.update_result = Some(UpdateUiState::Done(Err(UpdateError::Interrupted)));
                }
            }
        }
    }

    /// Le zoom peut être changé par les boutons comme par les raccourcis d'egui : les deux passent par
    /// `ctx.zoom_factor`, et c'est cette valeur unique qui est mémorisée.
    fn sync_zoom(&mut self, ctx: &egui::Context) {
        let factor = ctx.zoom_factor();
        if (factor - self.zoom).abs() > 0.001 {
            self.zoom = config::sanitize_zoom(factor);
            self.persist();
        }
    }

    /// Relevé de la géométrie à chaque frame.
    ///
    /// La taille vient de `inner_rect` et suffit : sous Wayland, `outer_rect` reste absent, et exiger la
    /// position revenait à ne rien mémoriser du tout. La position n'est retenue que si le compositeur la
    /// communique.
    fn track_geometry(&mut self, ctx: &egui::Context) {
        let (inner, outer) = ctx.input(|i| {
            let viewport = i.viewport();
            (viewport.inner_rect, viewport.outer_rect)
        });

        let Some(inner) = inner else { return };

        // `inner_rect` est en points d'interface, donc divisé par le zoom : on repasse en points logiques
        // pour que la taille mémorisée ne dépende pas du facteur de zoom en cours.
        let zoom = ctx.zoom_factor();
        let geometry = WindowGeometry {
            width: config::to_logical_points(inner.width(), zoom),
            height: config::to_logical_points(inner.height(), zoom),
            x: outer.map(|rect| config::to_logical_points(rect.min.x, zoom)),
            y: outer.map(|rect| config::to_logical_points(rect.min.y, zoom)),
        };

        if let Some(geometry) = config::sanitize_geometry(Some(geometry)) {
            if self.geometry != Some(geometry) {
                self.geometry = Some(geometry);
                self.persist_throttled();
            }
        }
    }

    /// Écriture au plus une fois toutes les trois secondes : une session GNOME qui se termine sans
    /// demander la fermeture de la fenêtre n'aura pas perdu la dernière taille.
    fn persist_throttled(&mut self) {
        let due = self
            .last_persist
            .map(|at| at.elapsed() >= GEOMETRY_SAVE_INTERVAL)
            .unwrap_or(true);
        if due {
            self.persist();
        }
    }

    /// Raccourcis consommés **avant** le dessin des champs de saisie : la combinaison ne doit pas insérer
    /// de saut de ligne dans la zone d'entrée.
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let run = ctx.input_mut(|i| {
            i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter))
        });
        let copy = ctx.input_mut(|i| {
            i.consume_shortcut(&KeyboardShortcut::new(
                Modifiers::COMMAND | Modifiers::SHIFT,
                Key::C,
            ))
        });

        if run && self.can_run() {
            self.start_operation();
        }
        if copy {
            self.copy_output(ctx);
        }
    }

    /// Barre supérieure : titre, zoom à trois contrôles, bascule de thème.
    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("barre_superieure").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if let Some(icon) = &self.icon {
                    ui.add(
                        egui::Image::new(icon)
                            .fit_to_exact_size(egui::vec2(24.0, 24.0))
                            .rounding(6.0)
                            .sense(egui::Sense::hover()),
                    )
                    .on_hover_text(self.t("app.icon_tooltip"));
                }
                ui.heading("encrypt-decryptR")
                    .on_hover_text(self.t("app.heading_tooltip"));

                // Déclaration gauche → droite (donc tabulation dans le bon sens), placement à droite.
                appearance::align_right(ui, egui::Id::new("barre_controles"), |ui| {
                    let factor = ctx.zoom_factor();
                    let can_zoom_in = factor < config::MAX_ZOOM - 0.001;
                    let can_zoom_out = factor > config::MIN_ZOOM + 0.001;

                    let zoom_out_tip = self.t("topbar.zoom_out");
                    if appearance::action(ui, "−", can_zoom_out, Some(&zoom_out_tip)) {
                        egui::gui_zoom::zoom_out(ctx);
                    }
                    if ui
                        .button(appearance::zoom_label(factor))
                        .on_hover_text(self.t("topbar.zoom_reset"))
                        .clicked()
                    {
                        ctx.set_zoom_factor(1.0);
                    }
                    let zoom_in_tip = self.t("topbar.zoom_in");
                    if appearance::action(ui, "+", can_zoom_in, Some(&zoom_in_tip)) {
                        egui::gui_zoom::zoom_in(ctx);
                    }

                    ui.separator();

                    let next = self.theme.toggled();
                    let next_name = self.t(theme_key(next)).to_lowercase();
                    let hover = self.t_args("topbar.theme_toggle_tooltip", &[("name", &next_name)]);
                    let current_name = self.t(theme_key(self.theme)).to_lowercase();
                    let theme_label =
                        self.t_args("topbar.theme_button", &[("name", &current_name)]);
                    if ui.button(theme_label).on_hover_text(hover).clicked() {
                        self.theme = next;
                        appearance::apply(ctx, self.theme);
                        self.persist();
                    }

                    ui.separator();

                    let current = self.translator.language();
                    let mut selected = current;
                    egui::ComboBox::from_id_salt("langue")
                        .selected_text(current.native_label())
                        .show_ui(ui, |ui| {
                            for language in Language::ALL {
                                ui.selectable_value(
                                    &mut selected,
                                    language,
                                    language.native_label(),
                                );
                            }
                        });
                    if selected != current {
                        self.set_language(selected);
                    }

                    ui.separator();

                    let about_tip = self.t("about.tooltip");
                    // Glyphe « i » simple : le symbole « ⓘ » n'existe pas dans les polices embarquées
                    // et s'affichait en carré blanc (« tofu ») sous toutes les plateformes.
                    if appearance::action(ui, "i", true, Some(&about_tip)) {
                        self.open_about();
                    }
                });
            });
            ui.add_space(4.0);
        });
    }

    fn engine_badge(&self, palette: &Palette) -> (egui::Color32, String, String) {
        match self.engine.kind {
            EngineKind::Native => (
                palette.muted,
                self.t("engine.badge.native"),
                self.t("engine.badge.native_tooltip"),
            ),
            EngineKind::Jar => {
                if self.verification_job.is_some() {
                    (
                        palette.warn,
                        self.t("engine.badge.verifying"),
                        self.t("engine.badge.verifying_tooltip"),
                    )
                } else {
                    match &self.verification {
                        Some(Ok(version)) => (
                            palette.ok,
                            self.t("engine.badge.verified"),
                            self.t_args("engine.verified_message", &[("version", version)]),
                        ),
                        Some(Err(error)) => (
                            palette.error,
                            self.t("engine.badge.failed"),
                            self.translator.error(error),
                        ),
                        None if self.engine.jar_path.is_none() => (
                            palette.error,
                            self.t("engine.badge.no_jar"),
                            self.t("engine.badge.no_jar_tooltip"),
                        ),
                        None => (
                            palette.warn,
                            self.t("engine.badge.not_verified"),
                            self.t("engine.badge.not_verified_tooltip"),
                        ),
                    }
                }
            }
        }
    }

    fn engine_section(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let before = self.engine.kind;
        let native_label = self.t("engine.native");
        let jar_label = self.t("engine.jar");

        ui.horizontal(|ui| {
            ui.radio_value(&mut self.engine.kind, EngineKind::Native, native_label);
            ui.radio_value(&mut self.engine.kind, EngineKind::Jar, jar_label);

            appearance::align_right(ui, egui::Id::new("moteur_etat"), |ui| {
                let (color, text, tooltip) = self.engine_badge(palette);
                appearance::pill(ui, color, &text, Some(&tooltip));
            });
        });

        if self.engine.kind != before {
            self.engine.java = None;
            self.verified = false;
            self.verification = None;
            self.output.clear();
            self.error = None;
            self.persist();

            if self.engine.kind == EngineKind::Jar
                && engine::jar_is_usable(self.engine.jar_path.as_deref())
            {
                self.start_verification();
            }
        }

        if self.engine.kind == EngineKind::Jar {
            self.jar_details(ui, palette);
        }
    }

    fn jar_details(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        ui.add_space(6.0);

        let mut shown = match &self.engine.jar_path {
            Some(path) if path.is_file() => path.display().to_string(),
            Some(path) => self.t_args("jar.path_missing", &[("path", &path.display().to_string())]),
            None => String::new(),
        };

        let choose_label = self.t("jar.choose_button");
        let verify_label = self.t("jar.verify_button");
        let hint = self.t("jar.no_file_hint");
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 210.0).max(120.0);
            ui.add(
                egui::TextEdit::singleline(&mut shown)
                    .interactive(false)
                    .desired_width(width)
                    .hint_text(hint),
            );
            if appearance::action(ui, &choose_label, !self.busy(), None) {
                self.dialog.select_file();
            }
            if appearance::action(
                ui,
                &verify_label,
                !self.busy() && self.engine.jar_path.is_some(),
                None,
            ) {
                self.start_verification();
            }
        });

        let details_title = self.t("jar.details_header");
        let response = egui::CollapsingHeader::new(details_title)
            .open(Some(self.jar_details_open))
            .show(ui, |ui| {
                if let Some(verification) = &self.verification {
                    match verification {
                        Ok(version) => {
                            let message =
                                self.t_args("engine.verified_message", &[("version", version)]);
                            ui.colored_label(palette.ok, message);
                        }
                        Err(error) => {
                            ui.colored_label(palette.error, self.translator.error(error));
                        }
                    }
                    ui.add_space(4.0);
                }

                for key in [
                    "jar.prereq.java",
                    "jar.prereq.official",
                    "jar.prereq.passthrough",
                    "jar.prereq.key_visible",
                ] {
                    appearance::muted(ui, &self.translator.t(key));
                }
            });

        // L'ouverture est pilotée par nous (elle se replie seule après une vérification réussie), donc
        // c'est le clic sur l'en-tête qui fait foi, pas l'état interne d'egui.
        if response.header_response.clicked() {
            self.jar_details_open = !self.jar_details_open;
        }
    }

    fn cipher_section(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let options_before = (self.wrap_mule_syntax, self.use_random_iv);
        let operation_label = self.t("cipher.operation");
        let algorithm_label = self.t("cipher.algorithm");
        let mode_label = self.t("cipher.mode");
        let options_label = self.t("cipher.options");
        let key_label_text = self.t("cipher.key");
        let key_hint = self.t(key_hint_key(self.algorithm));
        let show_label = self.t("cipher.show_key");
        let hide_label = self.t("cipher.hide_key");
        let show_key_tip = self.t("cipher.show_key_tooltip");

        egui::Grid::new("parametres")
            .num_columns(2)
            .spacing([14.0, 8.0])
            .show(ui, |ui| {
                ui.label(operation_label);
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.operation, Operation::Encrypt, "Encrypt");
                    ui.selectable_value(&mut self.operation, Operation::Decrypt, "Decrypt");
                });
                ui.end_row();

                ui.label(algorithm_label);
                ui.horizontal(|ui| {
                    let mut algorithm = self.algorithm;
                    let mut mode = self.mode;
                    egui::ComboBox::from_id_salt("algo_combo")
                        .selected_text(algorithm.name())
                        .show_ui(ui, |ui| {
                            for candidate in Algorithm::ALL {
                                ui.selectable_value(&mut algorithm, candidate, candidate.name());
                            }
                        });
                    if !CipherMode::allowed_for(algorithm).contains(&mode) {
                        mode = CipherMode::Cbc;
                    }

                    ui.add_space(12.0);
                    ui.label(mode_label);
                    egui::ComboBox::from_id_salt("mode_combo")
                        .selected_text(mode.name())
                        .show_ui(ui, |ui| {
                            for candidate in CipherMode::allowed_for(algorithm) {
                                ui.selectable_value(&mut mode, *candidate, candidate.name());
                            }
                        });
                    self.algorithm = algorithm;
                    self.mode = mode;
                });
                ui.end_row();

                ui.label(options_label);
                ui.horizontal(|ui| {
                    // GCM force un nonce aléatoire, ECB n'utilise aucun IV : la case est grisée dans
                    // ces deux cas, sans toucher au réglage mémorisé par l'utilisateur.
                    let random_iv_label = "Random IV (--use-random-iv)";
                    match self.mode {
                        CipherMode::Gcm => {
                            let mut shown = true;
                            ui.add_enabled(false, egui::Checkbox::new(&mut shown, random_iv_label));
                        }
                        CipherMode::Ecb => {
                            let mut shown = false;
                            ui.add_enabled(false, egui::Checkbox::new(&mut shown, random_iv_label));
                        }
                        _ => {
                            ui.checkbox(&mut self.use_random_iv, random_iv_label);
                        }
                    }
                    if self.operation == Operation::Encrypt {
                        ui.checkbox(&mut self.wrap_mule_syntax, "Format Mule ![...]");
                    }
                });
                ui.end_row();

                ui.label(key_label_text);
                ui.horizontal(|ui| {
                    // Bouton « Afficher » (~80 px) + pastille d'état (~140 px) : on leur réserve la place,
                    // sinon la ligne dépasse la largeur du bloc et rogne le bord droit de la fenêtre.
                    let width = (ui.available_width() - 230.0).max(120.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.key)
                            .password(!self.show_key)
                            .desired_width(width)
                            .hint_text(key_hint),
                    );
                    let label = if self.show_key {
                        &hide_label
                    } else {
                        &show_label
                    };
                    if ui.button(label).on_hover_text(show_key_tip).clicked() {
                        self.show_key = !self.show_key;
                    }

                    let status = appearance::key_status(&self.key, self.algorithm);
                    let color = match status {
                        KeyStatus::Empty => palette.muted,
                        KeyStatus::Valid(_) => palette.ok,
                        KeyStatus::Invalid(_) => palette.warn,
                    };
                    appearance::pill(
                        ui,
                        color,
                        &appearance::key_label(status, &self.translator),
                        None,
                    );
                });
                ui.end_row();
            });

        if self.algorithm != Algorithm::Aes {
            appearance::muted(ui, &self.t("cipher.legacy_warning"));
        }

        // Les deux cases sont des préférences durables : on les écrit dès qu'elles changent, pour qu'elles
        // survivent même à une fermeture brutale.
        if (self.wrap_mule_syntax, self.use_random_iv) != options_before {
            self.persist();
        }
    }

    fn input_section(&mut self, ui: &mut egui::Ui) {
        let field_label = match self.operation {
            Operation::Encrypt => self.t("input.label_encrypt"),
            Operation::Decrypt => self.t("input.label_decrypt"),
        };
        let paste_label = self.t("input.paste_button");
        let paste_tip = self.t("input.paste_tooltip");
        let clear_label = self.t("input.clear_button");

        ui.horizontal(|ui| {
            ui.add(egui::Label::new(field_label).truncate());

            appearance::align_right(ui, egui::Id::new("entree_actions"), |ui| {
                if appearance::action(ui, &paste_label, !self.busy(), Some(&paste_tip)) {
                    self.paste_requested = true;
                }
                if appearance::action(ui, &clear_label, !self.input.is_empty(), None) {
                    self.input.clear();
                }
            });
        });

        let response = ui.add(
            egui::TextEdit::multiline(&mut self.input)
                .desired_rows(4)
                .desired_width(f32::INFINITY)
                .hint_text(match self.operation {
                    Operation::Encrypt => "secret",
                    Operation::Decrypt => "gmhxU9Ir4kk8AGO/NHD3cQ==",
                }),
        );

        // egui 0.29 ne lit pas le presse-papier directement : on donne le focus au champ puis on demande
        // le collage au processus, qui livre un événement `Paste` au champ focalisé.
        if self.paste_requested {
            self.paste_requested = false;
            response.request_focus();
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
    }

    fn action_row(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        ui.add_space(10.0);

        let label = if self.operation_job.is_some() {
            self.t("action.running")
        } else {
            match self.operation {
                Operation::Encrypt => self.t("action.encrypt"),
                Operation::Decrypt => self.t("action.decrypt"),
            }
        };
        let shortcut_tip = self.t("action.shortcut_tooltip");

        let enabled = self.can_run();
        // Jamais désactivé au sens d'egui : un bouton désactivé interrompt la chaîne de tabulation.
        let text = if enabled {
            egui::RichText::new(label).size(15.0)
        } else {
            egui::RichText::new(label).size(15.0).weak()
        };
        let response = ui
            .add(egui::Button::new(text).min_size(egui::vec2(150.0, 34.0)))
            .on_hover_text(shortcut_tip);
        if response.clicked() && enabled {
            self.start_operation();
        }

        if self.engine.kind == EngineKind::Jar && !self.verified && self.verification_job.is_none()
        {
            ui.add_space(4.0);
            appearance::muted(ui, &self.t("action.verify_first"));
        }

        if let Some(err) = &self.error {
            let message = self.translator.error(err);
            ui.add_space(8.0);
            egui::Frame::none()
                .fill(palette.surface)
                .stroke(egui::Stroke::new(1.0_f32, palette.error))
                .rounding(6.0)
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(egui::RichText::new(message).color(palette.error));
                });
        }
    }

    fn result_panel(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let copied = self
            .copied_at
            .map(|at| at.elapsed() < COPY_FEEDBACK)
            .unwrap_or(false);

        ui.add_space(8.0);
        let title = self.t("result.title");
        let copy_tip = self.t("result.copy_tooltip");
        let copy_label = if copied {
            self.t("result.copied")
        } else {
            self.t("result.copy")
        };
        let clear_label = self.t("result.clear");
        let char_count = if self.output.is_empty() {
            None
        } else {
            Some(self.t_args(
                "result.char_count",
                &[("count", &self.output.chars().count().to_string())],
            ))
        };
        let hint = self.t("result.hint");

        ui.horizontal(|ui| {
            appearance::title(ui, palette, &title);
            if let Some(char_count) = &char_count {
                appearance::muted(ui, char_count);
            }

            appearance::align_right(ui, egui::Id::new("resultat_actions"), |ui| {
                if appearance::action(ui, &copy_label, !self.output.is_empty(), Some(&copy_tip)) {
                    self.copy_output(ui.ctx());
                }
                if appearance::action(ui, &clear_label, !self.output.is_empty(), None) {
                    self.output.clear();
                    self.copied_at = None;
                }
            });
        });

        let height = (ui.available_height() - 8.0).max(60.0);
        let width = ui.available_width();
        ui.add_sized(
            [width, height],
            egui::TextEdit::multiline(&mut self.output)
                .desired_width(f32::INFINITY)
                .hint_text(hint),
        );

        if copied {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        } else if self.copied_at.is_some() {
            self.copied_at = None;
        }
    }
}

/// Clé i18n du libellé d'un thème.
fn theme_key(theme: AppTheme) -> &'static str {
    match theme {
        AppTheme::Dark => "theme.dark",
        AppTheme::Light => "theme.light",
    }
}

/// Clé i18n du texte d'aide de la clé pour un algorithme.
fn key_hint_key(algorithm: Algorithm) -> &'static str {
    match algorithm {
        Algorithm::Aes => "cipher.key_hint.aes",
        Algorithm::Blowfish => "cipher.key_hint.blowfish",
        Algorithm::Des => "cipher.key_hint.des",
        Algorithm::Desede => "cipher.key_hint.desede",
        Algorithm::Rc2 => "cipher.key_hint.rc2",
    }
}

fn build_dialog(jar_path: Option<&Path>, language: Language) -> FileDialog {
    let translator = Translator::new(language);
    let title = translator.t("file_dialog.title");
    let filter = translator.t("file_dialog.filter_jar");
    let mut dialog = FileDialog::new()
        .title(&title)
        .add_file_filter(
            &filter,
            Arc::new(|path: &Path| {
                path.extension()
                    .map(|ext| ext.eq_ignore_ascii_case("jar"))
                    .unwrap_or(false)
            }),
        )
        .default_file_filter(&filter);

    if let Some(parent) = jar_path.and_then(|path| path.parent()) {
        if parent.is_dir() {
            dialog = dialog.initial_directory(parent.to_path_buf());
        }
    }

    dialog
}

impl eframe::App for MuleApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_jobs(ctx);
        self.sync_zoom(ctx);
        self.handle_shortcuts(ctx);
        self.track_geometry(ctx);

        self.dialog.update(ctx);
        if let Some(path) = self.dialog.take_selected() {
            self.set_jar(path);
        }

        if ctx.input(|i| i.viewport().close_requested()) && !self.geometry_saved {
            self.geometry_saved = true;
            self.persist();
        }

        self.ui(ctx);
    }
}

impl MuleApp {
    /// Corps de l'interface, séparé de `App::update` pour pouvoir être exercé sans fenêtre dans les tests
    /// (ordre de tabulation notamment).
    fn ui(&mut self, ctx: &egui::Context) {
        // Échap ferme la fenêtre « À propos » sans toucher au reste de l'interface.
        if self.about_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close_about();
        }

        self.top_bar(ctx);

        // La palette est calculée après la barre : une bascule de thème clique dans `top_bar` et doit
        // s'appliquer dès la frame courante, sans attendre la suivante.
        let palette = appearance::palette(self.theme);

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(warning) = &self.config_warning {
                ui.colored_label(palette.warn, self.translator.error(warning));
            }

            // Partage explicite de la hauteur : les paramètres d'un côté, le résultat de l'autre, une
            // poignée entre les deux. La hauteur du résultat ne dépend JAMAIS de son propre contenu —
            // c'est ce qui faisait dériver le panneau à chaque frame avec un panneau egui auto-dimensionné.
            let area = ui.max_rect();
            let total = area.height();

            // Hauteur du résultat = la plus petite de deux valeurs :
            //   • sa part (34 % par défaut, réglable à la poignée) ;
            //   • la place que le contenu des paramètres lui laisse.
            // Quand le bloc JAR se déplie, le résultat cède donc la place vers le bas jusqu'à son plancher,
            // au lieu de forcer un défilement pour atteindre le bouton d'action.
            // Aucune boucle : le contenu des paramètres ne dépend pas de la hauteur du résultat.
            let ratio_height = total * self.result_ratio;
            let content_height = total - self.params_content_height - RESULT_HANDLE;
            let result_height = ratio_height
                .min(content_height)
                .clamp(MIN_RESULT_HEIGHT, total * MAX_RESULT_RATIO)
                .min((total - MIN_RESULT_HEIGHT).max(MIN_RESULT_HEIGHT));
            let params_height = (total - result_height - RESULT_HANDLE).max(0.0);

            let params = ui.allocate_ui_with_layout(
                egui::vec2(area.width(), params_height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let engine_heading = self.t("section.engine");
                            appearance::section(ui, &palette, &engine_heading, |ui| {
                                self.engine_section(ui, &palette)
                            });
                            let cipher_heading = self.t("section.cipher");
                            appearance::section(ui, &palette, &cipher_heading, |ui| {
                                self.cipher_section(ui, &palette)
                            });
                            let input_heading = self.t("section.input");
                            appearance::section(ui, &palette, &input_heading, |ui| {
                                self.input_section(ui)
                            });

                            self.action_row(ui, &palette);
                            ui.add_space(10.0);
                        })
                },
            );

            // Mesure du contenu réel des paramètres, utilisée à la frame suivante pour laisser la place
            // au résultat. Elle ne dépend que de la largeur et du contenu, jamais de la hauteur allouée.
            self.params_content_height = params.inner.content_size.y;

            // Poignée de redimensionnement uniquement : `focusable: false` pour qu'elle ne capte pas la
            // tabulation entre le bouton d'action et le résultat.
            let (handle, response) = ui.allocate_exact_size(
                egui::vec2(area.width(), RESULT_HANDLE),
                egui::Sense {
                    click: false,
                    drag: true,
                    focusable: false,
                },
            );
            let response = response.on_hover_cursor(egui::CursorIcon::ResizeVertical);
            ui.painter().hline(
                handle.x_range(),
                handle.center().y,
                egui::Stroke::new(1.0_f32, palette.border),
            );

            if response.dragged() {
                if let Some(pointer) = ui.ctx().pointer_interact_pos() {
                    let ratio = (area.bottom() - pointer.y) / total.max(1.0);
                    self.result_ratio = ratio.clamp(MIN_RESULT_RATIO, MAX_RESULT_RATIO);
                }
            }

            ui.allocate_ui_with_layout(
                egui::vec2(area.width(), result_height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| self.result_panel(ui, &palette),
            );
        });

        if self.about_open {
            self.about_window(ctx, &palette);
        }
    }

    /// Fenêtre « À propos » : rendue par `about::show`, actions traitées ici.
    fn about_window(&mut self, ctx: &egui::Context, palette: &Palette) {
        let current_version = env!("CARGO_PKG_VERSION");
        let checking = matches!(self.update_result, Some(UpdateUiState::Checking));
        let result = match &self.update_result {
            Some(UpdateUiState::Done(result)) => Some(result),
            _ => None,
        };
        let mut open = self.about_open;
        let actions = about::show(
            ctx,
            AboutView {
                open: &mut open,
                current_version,
                checking,
                result,
                link_error: self.link_error,
                translator: &self.translator,
                palette,
            },
        );

        let close = !open;
        for action in actions {
            match action {
                AboutAction::CheckUpdates => self.start_update_check(),
                AboutAction::OpenUrl(url) => {
                    if webbrowser::open(&url).is_err() {
                        self.link_error = Some("error.about.open_link");
                    }
                }
            }
        }
        if close {
            self.close_about();
        }
    }
}

#[cfg(test)]
mod focus_tests {
    use super::*;
    use std::sync::Mutex;

    /// Les tests qui posent `XDG_CONFIG_HOME` partagent la variable d'environnement du processus :
    /// ils se sérialisent sur ce verrou pour ne pas écrire dans le dossier l'un de l'autre.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn screen() -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(900.0, 900.0),
            )),
            ..Default::default()
        }
    }

    fn tab() -> egui::RawInput {
        let mut input = screen();
        input.events.push(egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        input
    }

    /// Trace l'ordre de tabulation réel de l'application, sans fenêtre ni serveur d'affichage.
    fn tabulation() -> Vec<egui::Rect> {
        let mut app = MuleApp::new(Config::default(), None);
        let ctx = egui::Context::default();
        let _ = ctx.run(screen(), |ctx| app.ui(ctx));

        let mut rects = Vec::new();
        for _ in 0..40 {
            let _ = ctx.run(tab(), |ctx| app.ui(ctx));
            if let Some(id) = ctx.memory(|m| m.focused()) {
                if let Some(response) = ctx.read_response(id) {
                    eprintln!("focus id={id:?} rect={:?}", response.rect);
                    rects.push(response.rect);
                }
            }
        }
        rects
    }

    fn click(pos: egui::Pos2) -> egui::RawInput {
        let mut input = screen();
        input.events.push(egui::Event::PointerMoved(pos));
        input.events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        input
    }

    #[test]
    fn cocher_format_mule_ecrit_le_fichier() {
        let _garde = ENV_LOCK.lock().unwrap_or_else(|poison| poison.into_inner());
        let dir = std::env::temp_dir().join("edr-test-config-memoire");
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);

        let mut app = MuleApp::new(Config::default(), None);
        assert!(app.wrap_mule_syntax);
        let ctx = egui::Context::default();
        let _ = ctx.run(screen(), |ctx| app.ui(ctx));

        // Case « Format Mule », relevée sur la trace de tabulation.
        let pos = egui::pos2(300.0, 212.0);
        let _ = ctx.run(click(pos), |ctx| app.ui(ctx));
        let mut relache = screen();
        relache.events.push(egui::Event::PointerMoved(pos));
        let _ = ctx.run(relache, |ctx| app.ui(ctx));
        let mut relache = screen();
        relache.events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        let _ = ctx.run(relache, |ctx| app.ui(ctx));

        let chemin = dir.join("encrypt-decryptR").join("config.json");
        let contenu = std::fs::read_to_string(&chemin)
            .unwrap_or_else(|e| panic!("fichier absent ({}): {e}", chemin.display()));
        eprintln!("--- config écrite ---\n{contenu}");
        assert!(
            contenu.contains("\"wrap_mule_syntax\": false"),
            "la case cochée/décochée n'est pas écrite"
        );
    }

    #[test]
    fn bascule_de_langue_ecrit_le_fichier_et_affiche_sans_panique() {
        let _garde = ENV_LOCK.lock().unwrap_or_else(|poison| poison.into_inner());
        let dir = std::env::temp_dir().join("edr-test-config-langue");
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);

        let mut app = MuleApp::new(Config::default(), None);
        assert_eq!(app.translator.language(), Language::Fr);
        let ctx = egui::Context::default();
        let _ = ctx.run(screen(), |ctx| app.ui(ctx));

        app.set_language(Language::En);
        assert_eq!(app.translator.language(), Language::En);
        assert_eq!(app.t("cipher.key"), "Key");
        let _ = ctx.run(screen(), |ctx| app.ui(ctx));

        let chemin = dir.join("encrypt-decryptR").join("config.json");
        let contenu = std::fs::read_to_string(&chemin)
            .unwrap_or_else(|e| panic!("fichier absent ({}): {e}", chemin.display()));
        assert!(
            contenu.contains("\"language\": \"en\""),
            "la langue n'est pas écrite : {contenu}"
        );

        app.set_language(Language::Fr);
        let _ = ctx.run(screen(), |ctx| app.ui(ctx));
        let contenu = std::fs::read_to_string(&chemin).unwrap();
        assert!(contenu.contains("\"language\": \"fr\""));
        assert_eq!(app.t("cipher.key"), "Clé");
    }

    #[test]
    fn modes_filtres_et_bascule_sur_cbc() {
        let mut app = MuleApp::new(Config::default(), None);
        let ctx = egui::Context::default();
        app.algorithm = Algorithm::Aes;
        app.mode = CipherMode::Gcm;
        let _ = ctx.run(screen(), |ctx| app.ui(ctx));
        assert_eq!(app.mode, CipherMode::Gcm);

        // GCM n'existe pas pour DES : le mode retombe sur CBC.
        app.algorithm = Algorithm::Des;
        let _ = ctx.run(screen(), |ctx| app.ui(ctx));
        assert_eq!(app.mode, CipherMode::Cbc);

        // CFB reste valide quand on change d'algorithme : il est conservé.
        app.mode = CipherMode::Cfb;
        let _ = ctx.run(screen(), |ctx| app.ui(ctx));
        app.algorithm = Algorithm::Blowfish;
        let _ = ctx.run(screen(), |ctx| app.ui(ctx));
        assert_eq!(app.mode, CipherMode::Cfb);
    }

    #[test]
    fn case_random_iv_grisee_ne_touche_pas_le_reglage_memorise() {
        let mut app = MuleApp::new(Config::default(), None);
        app.use_random_iv = true;
        let ctx = egui::Context::default();
        for mode in [CipherMode::Ecb, CipherMode::Gcm, CipherMode::Cbc] {
            app.mode = mode;
            let _ = ctx.run(screen(), |ctx| app.ui(ctx));
            assert!(app.use_random_iv, "réglage modifié par le mode {mode:?}");
        }
    }

    #[test]
    fn nouveaux_textes_affiches_dans_les_deux_langues_sans_panique() {
        let mut app = MuleApp::new(Config::default(), None);
        let ctx = egui::Context::default();
        for language in Language::ALL {
            app.translator.set_language(language);
            for algorithm in Algorithm::ALL {
                app.algorithm = algorithm;
                if algorithm == Algorithm::Aes {
                    app.mode = CipherMode::Gcm;
                }
                let _ = ctx.run(screen(), |ctx| app.ui(ctx));
            }
            for key in [
                key_hint_key(Algorithm::Aes),
                key_hint_key(Algorithm::Blowfish),
                key_hint_key(Algorithm::Des),
                key_hint_key(Algorithm::Desede),
                key_hint_key(Algorithm::Rc2),
            ] {
                assert_ne!(app.t(key), key);
            }
        }
    }

    #[test]
    fn fenetre_about_s_ouvre_et_echap_la_ferme() {
        let mut app = MuleApp::new(Config::default(), None);
        let ctx = egui::Context::default();
        app.open_about();
        assert!(app.about_open);
        assert!(app.update_result.is_none());

        let _ = ctx.run(screen(), |ctx| app.ui(ctx));

        let mut esc = screen();
        esc.events.push(egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        let _ = ctx.run(esc, |ctx| app.ui(ctx));
        assert!(!app.about_open);
    }

    #[test]
    fn about_affiche_les_trois_verdicts_dans_les_deux_langues() {
        let mut app = MuleApp::new(Config::default(), None);
        let ctx = egui::Context::default();
        let up_to_date = Ok(UpdateOutcome::UpToDate(
            update::Version::parse("0.3.1").unwrap(),
        ));
        let newer = Ok(UpdateOutcome::Newer {
            version: update::Version::parse("0.4.0").unwrap(),
            url: "https://example.org/release".to_string(),
        });
        let failure = Err(UpdateError::Timeout(8));

        for language in Language::ALL {
            app.translator.set_language(language);
            for state in [
                UpdateUiState::Checking,
                UpdateUiState::Done(up_to_date.clone()),
                UpdateUiState::Done(newer.clone()),
                UpdateUiState::Done(failure.clone()),
            ] {
                app.open_about();
                app.update_result = Some(state);
                let _ = ctx.run(screen(), |ctx| app.ui(ctx));
                assert!(app.about_open);
            }
        }
    }

    #[test]
    fn fermer_about_oublie_le_resultat_et_rouvrir_repart_neutre() {
        let mut app = MuleApp::new(Config::default(), None);
        let ctx = egui::Context::default();
        app.open_about();
        app.update_result = Some(UpdateUiState::Done(Err(UpdateError::Network(
            "refused".to_string(),
        ))));
        app.link_error = Some("error.about.open_link");
        app.close_about();
        assert!(!app.about_open);
        assert!(app.update_result.is_none());
        assert!(app.link_error.is_none());

        app.open_about();
        assert!(app.update_result.is_none());
        assert!(app.link_error.is_none());
        let _ = ctx.run(screen(), |ctx| app.ui(ctx));
        assert!(app.about_open);
    }

    #[test]
    fn tabulation_suit_l_ordre_visuel_de_haut_en_bas() {
        let rects = tabulation();

        // Un cycle complet : on s'arrête au retour en haut de l'écran.
        let mut cycle = Vec::new();
        for rect in &rects {
            if let Some(previous) = cycle.last() {
                let previous: &egui::Rect = previous;
                if rect.top() < previous.top() - 1.0 {
                    break;
                }
            }
            cycle.push(*rect);
        }

        // Les zones multilignes (entrée et résultat) et le bouton d'action doivent être atteints.
        assert!(
            cycle.iter().any(|r| r.height() > 50.0 && r.top() > 200.0),
            "la zone de saisie n'est jamais atteinte : {cycle:?}"
        );
        assert!(
            cycle.iter().any(|r| r.height() > 30.0 && r.width() > 140.0),
            "le bouton d'action n'est jamais atteint : {cycle:?}"
        );
        assert!(cycle.len() >= 15, "cycle trop court : {}", cycle.len());

        // Ordre de haut en bas.
        for paire in cycle.windows(2) {
            assert!(
                paire[1].top() >= paire[0].top() - 1.0,
                "la tabulation remonte dans l'écran : {:.0} → {:.0}",
                paire[0].top(),
                paire[1].top()
            );
        }
    }
}
