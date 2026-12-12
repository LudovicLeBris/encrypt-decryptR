#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod crypto;

use crypto::{Algorithm, CipherMode, Operation};
use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([520.0, 440.0])
            .with_min_inner_size([420.0, 380.0]),
        ..Default::default()
    };

    eframe::run_native(
        "MuleSoft Secure Properties",
        options,
        Box::new(|_cc| Ok(Box::<MuleApp>::default())),
    )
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
}

impl Default for MuleApp {
    fn default() -> Self {
        Self {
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
        }
    }
}

impl eframe::App for MuleApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("MuleSoft Secure Properties Tool");
            ui.add_space(8.0);

            // Ligne 1 : Opération (Encrypt / Decrypt)
            ui.horizontal(|ui| {
                ui.label("Opération :");
                ui.selectable_value(&mut self.operation, Operation::Encrypt, "Encrypt");
                ui.selectable_value(&mut self.operation, Operation::Decrypt, "Decrypt");
            });

            ui.add_space(6.0);

            // Ligne 2 : Algorithme et Mode (extensibles)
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
            let btn_label = match self.operation {
                Operation::Encrypt => "Chiffrer",
                Operation::Decrypt => "Déchiffrer",
            };
            if ui.button(btn_label).clicked() {
                match crypto::process(
                    self.operation,
                    self.algorithm,
                    self.mode,
                    &self.key,
                    &self.input,
                    self.use_random_iv,
                ) {
                    Ok(res) => {
                        self.error = None;
                        self.output = if self.operation == Operation::Encrypt && self.wrap_mule_syntax {
                            format!("![{}]", res)
                        } else {
                            res
                        };
                    }
                    Err(err) => {
                        self.error = Some(err);
                        self.output.clear();
                    }
                }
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