#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod crypto;
mod engine;
mod jar;

#[cfg(test)]
mod integration_tests;

use config::{Config, EngineKind};
use crypto::{Algorithm, CipherMode, Operation};
use eframe::egui;
use egui_file_dialog::FileDialog;
use engine::{Engine, Request};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([560.0, 640.0])
            .with_min_inner_size([460.0, 540.0]),
        ..Default::default()
    };

    eframe::run_native(
        "MuleSoft Secure Properties",
        options,
        Box::new(|_cc| Ok(Box::<MuleApp>::default())),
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
}

impl Default for MuleApp {
    fn default() -> Self {
        let (config, warning) = config::load();
        let engine = Engine {
            kind: config.engine,
            jar_path: config.jar_path.clone(),
            java: None,
        };

        let mut app = Self {
            operation: Operation::Encrypt,
            algorithm: Algorithm::Aes,
            mode: CipherMode::Cbc,
            use_random_iv: false,
            wrap_mule_syntax: true,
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

impl MuleApp {
    fn busy(&self) -> bool {
        self.operation_job.is_some() || self.verification_job.is_some()
    }

    /// Réglages persistés : moteur choisi et chemin du JAR, rien d'autre.
    fn persist(&mut self) {
        let config = Config {
            version: 1,
            engine: self.engine.kind,
            jar_path: self.engine.jar_path.clone(),
        };
        if let Err(err) = config::save(&config) {
            self.config_warning = Some(err);
        }
    }

    fn set_jar(&mut self, path: PathBuf) {
        self.engine.jar_path = Some(path);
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

    fn engine_selector(&mut self, ui: &mut egui::Ui) {
        let before = self.engine.kind;

        ui.horizontal(|ui| {
            ui.label("Moteur :");
            ui.radio_value(&mut self.engine.kind, EngineKind::Native, "Interne");
            ui.radio_value(&mut self.engine.kind, EngineKind::Jar, "JAR MuleSoft");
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
    }

    fn jar_block(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);

        let mut shown = match &self.engine.jar_path {
            Some(path) if path.is_file() => path.display().to_string(),
            Some(path) => format!("{} (introuvable)", path.display()),
            None => String::new(),
        };

        ui.horizontal(|ui| {
            ui.label("JAR :");
            let width = (ui.available_width() - 150.0).max(120.0);
            ui.add_enabled(
                false,
                egui::TextEdit::singleline(&mut shown)
                    .desired_width(width)
                    .hint_text("aucun fichier sélectionné"),
            );
            if ui
                .add_enabled(!self.busy(), egui::Button::new("Choisir le JAR…"))
                .clicked()
            {
                self.dialog.select_file();
            }
        });

        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !self.busy() && self.engine.jar_path.is_some(),
                    egui::Button::new("Vérifier"),
                )
                .clicked()
            {
                self.start_verification();
            }

            match &self.verification {
                Some(Ok(message)) => {
                    ui.colored_label(egui::Color32::from_rgb(60, 160, 90), message);
                }
                Some(Err(message)) => {
                    ui.colored_label(egui::Color32::from_rgb(220, 60, 60), message);
                }
                None if self.verification_job.is_some() => {
                    ui.label("Vérification en cours…");
                }
                None => {}
            }
        });

        egui::CollapsingHeader::new("Prérequis du mode JAR")
            .default_open(!self.verified)
            .show(ui, |ui| {
                ui.label(
                    "• Java doit être installé et présent dans le PATH (Java 17 recommandé ; \
                     le JAR historique démarre dès Java 8, la variante -j17 exige Java 17).",
                );
                ui.label(
                    "• Le fichier doit être le secure-properties-tool.jar officiel de MuleSoft, \
                     pas une archive quelconque.",
                );
                ui.label(
                    "• L'algorithme et le mode sont transmis au JAR ; il valide lui-même la clé \
                     et ses messages d'erreur sont reproduits tels quels.",
                );
                ui.label(
                    "• La clé apparaît brièvement dans la liste des processus du système pendant \
                     l'exécution : c'est une limite du JAR, pas de l'outil.",
                );
            });
    }
}

impl eframe::App for MuleApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_jobs(ctx);

        self.dialog.update(ctx);
        if let Some(path) = self.dialog.take_selected() {
            self.set_jar(path);
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("MuleSoft Secure Properties Tool");
            ui.add_space(8.0);

            if let Some(warning) = &self.config_warning {
                ui.colored_label(egui::Color32::from_rgb(200, 150, 40), warning);
                ui.add_space(4.0);
            }

            self.engine_selector(ui);
            if self.engine.kind == EngineKind::Jar {
                self.jar_block(ui);
            }

            ui.separator();

            // Ligne : Opération (Encrypt / Decrypt)
            ui.horizontal(|ui| {
                ui.label("Opération :");
                ui.selectable_value(&mut self.operation, Operation::Encrypt, "Encrypt");
                ui.selectable_value(&mut self.operation, Operation::Decrypt, "Decrypt");
            });

            ui.add_space(6.0);

            // Ligne : Algorithme et Mode (extensibles)
            ui.horizontal(|ui| {
                ui.label("Algorithme :");
                egui::ComboBox::from_id_salt("algo_combo")
                    .selected_text(format!("{:?}", self.algorithm).to_uppercase())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.algorithm, Algorithm::Aes, "AES");
                    });

                ui.add_space(12.0);

                ui.label("Mode :");
                egui::ComboBox::from_id_salt("mode_combo")
                    .selected_text(format!("{:?}", self.mode).to_uppercase())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.mode, CipherMode::Cbc, "CBC");
                    });
            });

            ui.add_space(6.0);

            // Options supplémentaires
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.use_random_iv, "Random IV (--use-random-iv)");
                if self.operation == Operation::Encrypt {
                    ui.checkbox(&mut self.wrap_mule_syntax, "Format Mule ![...]");
                }
            });

            ui.separator();

            // Champ Clé avec indicateur de taille
            ui.horizontal(|ui| {
                ui.label(format!("Clé ({} octets) :", self.key.len()));
                ui.checkbox(&mut self.show_key, "Afficher");
            });
            ui.add(
                egui::TextEdit::singleline(&mut self.key)
                    .password(!self.show_key)
                    .desired_width(f32::INFINITY)
                    .hint_text("16, 24 ou 32 caractères pour AES"),
            );

            ui.add_space(8.0);

            // Champ Entrée
            ui.label(match self.operation {
                Operation::Encrypt => "Texte en clair :",
                Operation::Decrypt => "Valeur chiffrée (avec ou sans ![...]) :",
            });
            ui.add(
                egui::TextEdit::multiline(&mut self.input)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );

            ui.add_space(10.0);

            // Bouton d'action
            let btn_label = if self.operation_job.is_some() {
                "En cours…"
            } else {
                match self.operation {
                    Operation::Encrypt => "Chiffrer",
                    Operation::Decrypt => "Déchiffrer",
                }
            };
            let jar_ready = self.engine.kind == EngineKind::Native || self.verified;
            let can_run = !self.busy() && jar_ready;

            if ui
                .add_enabled(can_run, egui::Button::new(btn_label))
                .clicked()
            {
                self.start_operation();
            }

            if self.engine.kind == EngineKind::Jar
                && !self.verified
                && self.verification_job.is_none()
            {
                ui.add_space(4.0);
                ui.colored_label(
                    egui::Color32::from_rgb(200, 150, 40),
                    "Vérifiez d'abord la JVM et le JAR pour activer le calcul.",
                );
            }

            // Affichage des erreurs éventuelles
            if let Some(err) = &self.error {
                ui.add_space(6.0);
                ui.colored_label(egui::Color32::from_rgb(220, 60, 60), err);
            }

            ui.add_space(8.0);

            // Champ Résultat + Bouton Copier
            ui.horizontal(|ui| {
                ui.label("Résultat :");
                if !self.output.is_empty() && ui.button("Copier").clicked() {
                    ctx.copy_text(self.output.clone());
                }
            });
            ui.add(
                egui::TextEdit::multiline(&mut self.output)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
        });
    }
}
