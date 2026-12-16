// Application purement graphique : sans cet attribut, Windows ouvre une console à côté de la fenêtre,
// y compris pour un binaire de développement. La sortie standard reste visible quand l'exécutable est
// lancé depuis un terminal (les handles sont hérités).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod appearance;
mod config;
mod crypto;
mod engine;
mod jar;

#[cfg(test)]
mod integration_tests;

use appearance::{KeyStatus, Palette};
use config::{AppTheme, Config, EngineKind, WindowGeometry};
use crypto::{Algorithm, CipherMode, Operation};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use egui_file_dialog::FileDialog;
use engine::{Engine, Request};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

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
    rx: Receiver<Result<String, String>>,
}

/// Vérification de la JVM et du JAR en cours dans un fil de travail.
struct VerificationJob {
    rx: Receiver<(Option<PathBuf>, Result<String, String>)>,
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
    error: Option<String>,

    engine: Engine,
    /// Vrai seulement après une vérification réussie du JAR et de la JVM.
    verified: bool,
    verification: Option<Result<String, String>>,
    operation_job: Option<OperationJob>,
    verification_job: Option<VerificationJob>,
    config_warning: Option<String>,
    dialog: FileDialog,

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
    fn new(config: Config, warning: Option<String>) -> Self {
        let engine = Engine {
            kind: config.engine,
            jar_path: config.jar_path.clone(),
            java: None,
        };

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
            dialog: build_dialog(config.jar_path.as_deref()),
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
                    self.error = Some(err);
                    self.output.clear();
                }
                Err(TryRecvError::Empty) => {
                    self.operation_job = Some(job);
                    ctx.request_repaint_after(Duration::from_millis(50));
                }
                Err(TryRecvError::Disconnected) => {
                    self.error =
                        Some("Le calcul s'est interrompu de façon inattendue.".to_string());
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
                    self.verification = Some(Ok(format!("Java {version} — JAR vérifié")));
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
                    self.verification = Some(Err(
                        "La vérification s'est interrompue de façon inattendue.".to_string(),
                    ));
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
                    .on_hover_text("encrypt-decryptR — secure properties MuleSoft");
                }
                ui.heading("encrypt-decryptR")
                    .on_hover_text("Chiffrement des secure properties MuleSoft");

                // Déclaration gauche → droite (donc tabulation dans le bon sens), placement à droite.
                appearance::align_right(ui, egui::Id::new("barre_controles"), |ui| {
                    let factor = ctx.zoom_factor();
                    let can_zoom_in = factor < config::MAX_ZOOM - 0.001;
                    let can_zoom_out = factor > config::MIN_ZOOM + 0.001;

                    if appearance::action(
                        ui,
                        "−",
                        can_zoom_out,
                        Some("Réduire l'interface (Ctrl −)"),
                    ) {
                        egui::gui_zoom::zoom_out(ctx);
                    }
                    if ui
                        .button(appearance::zoom_label(factor))
                        .on_hover_text("Revenir à 100 % (Ctrl 0)")
                        .clicked()
                    {
                        ctx.set_zoom_factor(1.0);
                    }
                    if appearance::action(
                        ui,
                        "+",
                        can_zoom_in,
                        Some("Agrandir l'interface (Ctrl +)"),
                    ) {
                        egui::gui_zoom::zoom_in(ctx);
                    }

                    ui.separator();

                    let next = self.theme.toggled();
                    let hover = format!("Passer en thème {}", next.label().to_lowercase());
                    if ui
                        .button(format!("Thème : {}", self.theme.label().to_lowercase()))
                        .on_hover_text(hover)
                        .clicked()
                    {
                        self.theme = next;
                        appearance::apply(ctx, self.theme);
                        self.persist();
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
                "Moteur interne".to_string(),
                "Aucune dépendance externe : calcul embarqué.".to_string(),
            ),
            EngineKind::Jar => {
                if self.verification_job.is_some() {
                    (
                        palette.warn,
                        "Vérification…".to_string(),
                        "La JVM et le JAR sont en cours de contrôle.".to_string(),
                    )
                } else {
                    match &self.verification {
                        Some(Ok(message)) => {
                            (palette.ok, "JAR vérifié".to_string(), message.clone())
                        }
                        Some(Err(message)) => {
                            (palette.error, "JAR en échec".to_string(), message.clone())
                        }
                        None if self.engine.jar_path.is_none() => (
                            palette.error,
                            "JAR non choisi".to_string(),
                            "Sélectionnez le secure-properties-tool.jar officiel.".to_string(),
                        ),
                        None => (
                            palette.warn,
                            "JAR non vérifié".to_string(),
                            "Lancez « Vérifier » avant de calculer.".to_string(),
                        ),
                    }
                }
            }
        }
    }

    fn engine_section(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let before = self.engine.kind;

        ui.horizontal(|ui| {
            ui.radio_value(&mut self.engine.kind, EngineKind::Native, "Interne");
            ui.radio_value(&mut self.engine.kind, EngineKind::Jar, "JAR MuleSoft");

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
            Some(path) => format!("{} (introuvable)", path.display()),
            None => String::new(),
        };

        ui.horizontal(|ui| {
            let width = (ui.available_width() - 210.0).max(120.0);
            ui.add(
                egui::TextEdit::singleline(&mut shown)
                    .interactive(false)
                    .desired_width(width)
                    .hint_text("aucun fichier sélectionné"),
            );
            if appearance::action(ui, "Choisir le JAR…", !self.busy(), None) {
                self.dialog.select_file();
            }
            if appearance::action(
                ui,
                "Vérifier",
                !self.busy() && self.engine.jar_path.is_some(),
                None,
            ) {
                self.start_verification();
            }
        });

        let response = egui::CollapsingHeader::new("Détails et prérequis")
            .open(Some(self.jar_details_open))
            .show(ui, |ui| {
                if let Some(verification) = &self.verification {
                    match verification {
                        Ok(message) => {
                            ui.colored_label(palette.ok, message);
                        }
                        Err(message) => {
                            ui.colored_label(palette.error, message);
                        }
                    }
                    ui.add_space(4.0);
                }

                appearance::muted(
                    ui,
                    "• Java doit être installé et présent dans le PATH (Java 17 recommandé ; \
                     le JAR historique démarre dès Java 8, la variante -j17 exige Java 17).",
                );
                appearance::muted(
                    ui,
                    "• Le fichier doit être le secure-properties-tool.jar officiel de MuleSoft, \
                     pas une archive quelconque.",
                );
                appearance::muted(
                    ui,
                    "• L'algorithme et le mode sont transmis au JAR ; il valide lui-même la clé \
                     et ses messages d'erreur sont reproduits tels quels.",
                );
                appearance::muted(
                    ui,
                    "• La clé apparaît brièvement dans la liste des processus du système pendant \
                     l'exécution : c'est une limite du JAR, pas de l'outil.",
                );
            });

        // L'ouverture est pilotée par nous (elle se replie seule après une vérification réussie), donc
        // c'est le clic sur l'en-tête qui fait foi, pas l'état interne d'egui.
        if response.header_response.clicked() {
            self.jar_details_open = !self.jar_details_open;
        }
    }

    fn cipher_section(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let options_before = (self.wrap_mule_syntax, self.use_random_iv);

        egui::Grid::new("parametres")
            .num_columns(2)
            .spacing([14.0, 8.0])
            .show(ui, |ui| {
                ui.label("Opération");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.operation, Operation::Encrypt, "Encrypt");
                    ui.selectable_value(&mut self.operation, Operation::Decrypt, "Decrypt");
                });
                ui.end_row();

                ui.label("Algorithme");
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("algo_combo")
                        .selected_text(format!("{:?}", self.algorithm).to_uppercase())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.algorithm, Algorithm::Aes, "AES");
                        });

                    ui.add_space(12.0);
                    ui.label("Mode");
                    egui::ComboBox::from_id_salt("mode_combo")
                        .selected_text(format!("{:?}", self.mode).to_uppercase())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.mode, CipherMode::Cbc, "CBC");
                        });
                });
                ui.end_row();

                ui.label("Options");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.use_random_iv, "Random IV (--use-random-iv)");
                    if self.operation == Operation::Encrypt {
                        ui.checkbox(&mut self.wrap_mule_syntax, "Format Mule ![...]");
                    }
                });
                ui.end_row();

                ui.label("Clé");
                ui.horizontal(|ui| {
                    // Bouton « Afficher » (~80 px) + pastille d'état (~140 px) : on leur réserve la place,
                    // sinon la ligne dépasse la largeur du bloc et rogne le bord droit de la fenêtre.
                    let width = (ui.available_width() - 230.0).max(120.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.key)
                            .password(!self.show_key)
                            .desired_width(width)
                            .hint_text("16, 24 ou 32 caractères pour AES"),
                    );
                    let label = if self.show_key { "Masquer" } else { "Afficher" };
                    if ui
                        .button(label)
                        .on_hover_text("Révéler ou masquer la clé")
                        .clicked()
                    {
                        self.show_key = !self.show_key;
                    }

                    let status = appearance::key_status(&self.key);
                    let color = match status {
                        KeyStatus::Empty => palette.muted,
                        KeyStatus::Valid(_) => palette.ok,
                        KeyStatus::Invalid(_) => palette.warn,
                    };
                    appearance::pill(ui, color, &appearance::key_label(status), None);
                });
                ui.end_row();
            });

        // Les deux cases sont des préférences durables : on les écrit dès qu'elles changent, pour qu'elles
        // survivent même à une fermeture brutale.
        if (self.wrap_mule_syntax, self.use_random_iv) != options_before {
            self.persist();
        }
    }

    fn input_section(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add(
                egui::Label::new(match self.operation {
                    Operation::Encrypt => "Texte en clair",
                    Operation::Decrypt => "Valeur chiffrée (avec ou sans ![...])",
                })
                .truncate(),
            );

            appearance::align_right(ui, egui::Id::new("entree_actions"), |ui| {
                if appearance::action(
                    ui,
                    "Coller",
                    !self.busy(),
                    Some("Coller le presse-papier dans le champ"),
                ) {
                    self.paste_requested = true;
                }
                if appearance::action(ui, "Effacer", !self.input.is_empty(), None) {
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
            "En cours…"
        } else {
            match self.operation {
                Operation::Encrypt => "Chiffrer",
                Operation::Decrypt => "Déchiffrer",
            }
        };

        let enabled = self.can_run();
        // Jamais désactivé au sens d'egui : un bouton désactivé interrompt la chaîne de tabulation.
        let text = if enabled {
            egui::RichText::new(label).size(15.0)
        } else {
            egui::RichText::new(label).size(15.0).weak()
        };
        let response = ui
            .add(egui::Button::new(text).min_size(egui::vec2(150.0, 34.0)))
            .on_hover_text("Raccourci : Ctrl+Entrée");
        if response.clicked() && enabled {
            self.start_operation();
        }

        if self.engine.kind == EngineKind::Jar && !self.verified && self.verification_job.is_none()
        {
            ui.add_space(4.0);
            appearance::muted(
                ui,
                "Vérifiez d'abord la JVM et le JAR pour activer le calcul.",
            );
        }

        if let Some(err) = &self.error {
            ui.add_space(8.0);
            egui::Frame::none()
                .fill(palette.surface)
                .stroke(egui::Stroke::new(1.0_f32, palette.error))
                .rounding(6.0)
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(egui::RichText::new(err).color(palette.error));
                });
        }
    }

    fn result_panel(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let copied = self
            .copied_at
            .map(|at| at.elapsed() < COPY_FEEDBACK)
            .unwrap_or(false);

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            appearance::title(ui, palette, "Résultat");
            if !self.output.is_empty() {
                appearance::muted(ui, &format!("{} caractères", self.output.chars().count()));
            }

            appearance::align_right(ui, egui::Id::new("resultat_actions"), |ui| {
                let copy_label = if copied { "Copié" } else { "Copier" };
                if appearance::action(
                    ui,
                    copy_label,
                    !self.output.is_empty(),
                    Some("Raccourci : Ctrl+Maj+C"),
                ) {
                    self.copy_output(ui.ctx());
                }
                if appearance::action(ui, "Effacer", !self.output.is_empty(), None) {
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
                .hint_text("Le résultat s'affiche ici."),
        );

        if copied {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        } else if self.copied_at.is_some() {
            self.copied_at = None;
        }
    }
}

fn build_dialog(jar_path: Option<&Path>) -> FileDialog {
    let mut dialog = FileDialog::new()
        .title("Choisir secure-properties-tool.jar")
        .add_file_filter(
            "Fichiers JAR",
            Arc::new(|path: &Path| {
                path.extension()
                    .map(|ext| ext.eq_ignore_ascii_case("jar"))
                    .unwrap_or(false)
            }),
        )
        .default_file_filter("Fichiers JAR");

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
        self.top_bar(ctx);

        // La palette est calculée après la barre : une bascule de thème clique dans `top_bar` et doit
        // s'appliquer dès la frame courante, sans attendre la suivante.
        let palette = appearance::palette(self.theme);

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(warning) = &self.config_warning {
                ui.colored_label(palette.warn, warning);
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
                            appearance::section(ui, &palette, "MOTEUR", |ui| {
                                self.engine_section(ui, &palette)
                            });
                            appearance::section(ui, &palette, "CHIFFREMENT", |ui| {
                                self.cipher_section(ui, &palette)
                            });
                            appearance::section(ui, &palette, "ENTRÉE", |ui| {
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
    }
}

#[cfg(test)]
mod focus_tests {
    use super::*;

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
