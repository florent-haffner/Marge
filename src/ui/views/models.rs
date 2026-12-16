//! Local AI models card of the overview: the models of Ollama, Docker Model
//! Runner, the Hugging Face cache, LM Studio and loose GGUF files, with their
//! size and probable duplicates. Ticked models are removed after a
//! confirmation that lists them, by their tool when it has a command.

use std::collections::HashSet;

use egui::{Align, Layout, Margin, Ui, vec2};

use crate::i18n::{tr, trf};
use crate::models::{Inventory, Model, Removal};
use crate::ui::app::MargeApp;
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::theme::palette;
use crate::ui::widgets::{
    self, Choice, Confirm, badge_heading, caption, card, chip, primary_button,
};
use crate::util;

/// Rows shown before « Tout afficher ».
const SHOWN: usize = 8;

/// Models waiting for the user's go.
pub struct ModelPlan {
    pub models: Vec<Model>,
    /// « J'ai vérifié la liste », needed for several models.
    pub acknowledged: bool,
}

impl ModelPlan {
    fn size(&self) -> u64 {
        self.models.iter().map(|m| m.size).sum()
    }

    fn can_confirm(&self) -> bool {
        self.models.len() < 2 || self.acknowledged
    }
}

/// Identifies a model across measurements.
pub(crate) fn key(m: &Model) -> String {
    format!("{}|{}|{}", m.tool.id(), m.name, m.path.display())
}

/// What the ticks select, in list order.
pub(crate) fn picked(inv: &Inventory, picks: &HashSet<String>) -> Vec<Model> {
    inv.models
        .iter()
        .filter(|m| picks.contains(&key(m)))
        .cloned()
        .collect()
}

/// How the model will be removed, as the confirmation says it.
pub(crate) fn how(m: &Model) -> String {
    match &m.removal {
        Removal::Command { program, args } => trf(
            "par « {} {} »",
            &[
                &program
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                &args.join(" "),
            ],
        ),
        Removal::Trash(_) => tr("à la corbeille").to_owned(),
        Removal::Unavailable(why) => (*why).to_owned(),
    }
}

/// Second line of a row: tool, format, quantization, last use.
pub(crate) fn details(m: &Model) -> String {
    let mut parts = vec![m.tool.label().to_owned(), m.format.label().to_owned()];
    parts.extend(m.quant.clone());
    if let Some(t) = m.last_used {
        parts.push(trf("dernier usage {}", &[&util::date(t)]));
    }
    parts.join(" · ")
}

/// One model: tick, name, details, size. Returns `true` when the tick changed.
fn model_row(ui: &mut Ui, m: &Model, on: &mut bool, duplicate: bool) -> bool {
    let p = palette(ui.ctx());
    let mut changed = false;
    ui.horizontal(|ui| {
        changed = ui.checkbox(on, "").changed();
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.set_max_width(ui.available_width() - 150.0);
            ui.add(egui::Label::new(text(&m.name, 13.5, Weight::Semibold)).truncate())
                .on_hover_text(m.path.display().to_string());
            ui.add(
                egui::Label::new(text(details(m), 12.0, Weight::Regular).color(p.muted)).truncate(),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(text(util::size(m.size), 13.5, Weight::Semibold));
            if duplicate {
                chip(ui, tr("doublon probable"), p.warn);
            }
        });
    });
    changed
}

impl MargeApp {
    pub(crate) fn models_card(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        let mut picks = self.model_picks.clone();
        let mut go = None;
        let mut refresh = false;
        let mut show_all = self.models_all;
        let shown_card = card(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                badge_heading(
                    ui,
                    ph::CPU,
                    p.accent,
                    40.0,
                    text(tr("Modèles IA locaux"), 17.0, Weight::Semibold),
                    tr("Ollama, Docker Model Runner, Hugging Face, LM Studio et fichiers GGUF ou safetensors isolés de plus de 500 Mo."),
                );
            });
            ui.add_space(12.0);
            let Some(inv) = &self.models else {
                widgets::indeterminate_bar(ui, ui.available_width().min(320.0));
                return;
            };
            if inv.models.is_empty() {
                caption(ui, tr("Aucun modèle trouvé."));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    refresh = icon_refresh(ui);
                });
                return;
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(text(util::size(inv.total()), 22.0, Weight::Bold).color(p.text));
                ui.add_space(6.0);
                for (tool, size, n) in inv.by_tool() {
                    chip(
                        ui,
                        &format!("{} · {} · {}", tool.label(), n, util::size(size)),
                        p.accent,
                    );
                }
            });
            for d in &inv.duplicates {
                let names: Vec<String> = d
                    .models
                    .iter()
                    .map(|&i| format!("{} ({})", inv.models[i].name, inv.models[i].tool.label()))
                    .collect();
                ui.add(
                    egui::Label::new(
                        text(
                            trf(
                                "{}  Doublons probables · {} en trop : {}",
                                &[&ph::COPY, &util::size(d.extra), &names.join(", ")],
                            ),
                            12.5,
                            Weight::Medium,
                        )
                        .color(p.warn),
                    )
                    .wrap(),
                );
            }
            ui.add_space(8.0);
            let shown = if show_all { inv.models.len() } else { SHOWN };
            for (i, m) in inv.models.iter().enumerate().take(shown) {
                if i > 0 {
                    ui.separator();
                }
                let k = key(m);
                let mut on = picks.contains(&k);
                if model_row(ui, m, &mut on, inv.duplicated(i)) {
                    if on {
                        picks.insert(k);
                    } else {
                        picks.remove(&k);
                    }
                }
            }
            ui.add_space(10.0);
            let chosen = picked(inv, &picks);
            let blocked = chosen
                .iter()
                .find(|m| matches!(m.removal, Removal::Unavailable(_)));
            ui.horizontal(|ui| {
                if inv.models.len() > SHOWN {
                    let label = if show_all {
                        tr("Afficher moins").to_owned()
                    } else {
                        trf("Tout afficher ({})", &[&inv.models.len()])
                    };
                    if ui.link(text(label, 12.5, Weight::Medium)).clicked() {
                        show_all = !show_all;
                    }
                }
                if let Some(m) = blocked {
                    caption(ui, how(m));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let size: u64 = chosen.iter().map(|m| m.size).sum();
                    let can = !self.models_busy && !chosen.is_empty() && blocked.is_none();
                    let label = trf("{}  Supprimer · {}", &[&ph::TRASH, &util::size(size)]);
                    if ui
                        .add_enabled_ui(can, |ui| primary_button(ui, &label))
                        .inner
                        .clicked()
                    {
                        go = Some(chosen.clone());
                    }
                    if self.models_busy {
                        ui.spinner();
                    } else {
                        refresh = icon_refresh(ui);
                    }
                });
            });
        });
        if self.models_demo && self.screenshot.is_some() {
            shown_card.response.scroll_to_me(Some(Align::TOP));
        }
        self.model_picks = picks;
        self.models_all = show_all;
        if let Some(models) = go {
            self.pending_models = Some(ModelPlan {
                models,
                acknowledged: false,
            });
        }
        if refresh {
            self.refresh_models();
        }
    }

    /// Confirmation before removing models: each one, how, and its size.
    pub(crate) fn models_modal(&mut self, ctx: &egui::Context) {
        let Some(plan) = &mut self.pending_models else {
            return;
        };
        let p = palette(ctx);
        let spec = Confirm {
            id: "models-modal",
            width: 540.0,
            glyph: ph::CPU,
            color: p.danger,
            title: trf(
                "Supprimer {} modèle(s) · {} ?",
                &[&plan.models.len(), &util::size(plan.size())],
            ),
            subtitle: tr(
                "Ollama et Docker les suppriment eux-mêmes ; les autres vont à la corbeille.",
            )
            .into(),
            action: tr("Supprimer"),
            enabled: plan.can_confirm(),
        };
        let choice = widgets::confirm(ctx, &spec, |ui| {
            egui::Frame::new()
                .fill(p.surface_hover)
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(240.0)
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            for m in &plan.models {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 0.0;
                                        ui.set_max_width(ui.available_width() - 90.0);
                                        ui.add(
                                            egui::Label::new(text(&m.name, 13.0, Weight::Medium))
                                                .truncate(),
                                        );
                                        caption(ui, format!("{} — {}", m.tool.label(), how(m)));
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(text(util::size(m.size), 13.0, Weight::Semibold));
                                    });
                                });
                                ui.add_space(4.0);
                            }
                        });
                });
            ui.add_space(6.0);
            ui.label(
                text(
                    trf(
                        "{}  Un modèle supprimé devra être téléchargé de nouveau pour resservir.",
                        &[&ph::WARNING],
                    ),
                    12.5,
                    Weight::Medium,
                )
                .color(p.warn),
            );
            if plan.models.len() > 1 {
                ui.add_space(6.0);
                let ack = trf(
                    "J'ai vérifié la liste de ces {} éléments",
                    &[&util::count(plan.models.len() as u64)],
                );
                ui.checkbox(&mut plan.acknowledged, text(ack, 13.0, Weight::Medium));
            }
            ui.add_space(2.0);
            ui.allocate_space(vec2(0.0, 0.0));
        });
        match choice {
            Choice::Confirm => {
                if let Some(plan) = self.pending_models.take() {
                    self.model_picks.clear();
                    self.remove_models(plan.models);
                }
            }
            Choice::Cancel => self.pending_models = None,
            Choice::Pending => {}
        }
    }
}

/// Example models for the screenshots: no real name, path or size.
pub fn demo_models() -> Inventory {
    use crate::models::{Format, Tool};
    let home = crate::places::home().unwrap_or_default();
    let day = 86_400;
    let now = util::now();
    let m = |tool, name: &str, format, quant: Option<&str>, gb: f64, days: i64, removal| Model {
        tool,
        name: name.into(),
        format,
        quant: quant.map(str::to_owned),
        size: (gb * (1u64 << 30) as f64) as u64,
        path: home.join(name),
        last_used: Some(now - days * day),
        removal,
    };
    let rm = |tool: &str, name: &str| Removal::Command {
        program: std::path::PathBuf::from(tool),
        args: vec!["rm".into(), name.into()],
    };
    let trash = Removal::Trash(Vec::new());
    let models = vec![
        m(
            Tool::Ollama,
            "llama3.3:70b",
            Format::Ollama,
            Some("Q4_K_M"),
            39.6,
            41,
            rm("ollama", "llama3.3:70b"),
        ),
        m(
            Tool::LmStudio,
            "lmstudio-community/Mistral-Small-24B-GGUF",
            Format::Gguf,
            Some("Q6_K"),
            18.0,
            96,
            trash.clone(),
        ),
        m(
            Tool::Docker,
            "ai/mistral-small:24B-Q4_K_M",
            Format::Gguf,
            Some("Q4_K_M"),
            13.3,
            12,
            rm("docker", "ai/mistral-small"),
        ),
        m(
            Tool::HuggingFace,
            "mlx-community/Mistral-Small-24B-4bit",
            Format::Safetensors,
            Some("4bit"),
            12.4,
            210,
            trash.clone(),
        ),
        m(
            Tool::Ollama,
            "gemma3:12b",
            Format::Ollama,
            Some("Q4_K_M"),
            8.1,
            3,
            rm("ollama", "gemma3:12b"),
        ),
        m(
            Tool::Loose,
            "phi-4-Q8_0.gguf",
            Format::Gguf,
            Some("Q8_0"),
            15.6,
            380,
            trash.clone(),
        ),
        m(
            Tool::HuggingFace,
            "openai/whisper-large-v3",
            Format::Safetensors,
            None,
            2.9,
            64,
            trash,
        ),
        m(
            Tool::Ollama,
            "nomic-embed-text:latest",
            Format::Ollama,
            Some("F16"),
            0.27,
            7,
            rm("ollama", "nomic-embed-text"),
        ),
    ];
    crate::models::inventory(models)
}

fn icon_refresh(ui: &mut Ui) -> bool {
    widgets::icon_button(ui, ph::ARROWS_CLOCKWISE, tr("Actualiser")).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Format, Tool};
    use std::path::PathBuf;

    fn model(tool: Tool, name: &str, removal: Removal) -> Model {
        Model {
            tool,
            name: name.into(),
            format: Format::Gguf,
            quant: Some("Q4_K_M".into()),
            size: 1 << 30,
            path: PathBuf::from("/m"),
            last_used: None,
            removal,
        }
    }

    #[test]
    fn the_confirmation_says_how_each_model_goes() {
        let cmd = model(
            Tool::Ollama,
            "qwen3:8b",
            Removal::Command {
                program: PathBuf::from("/opt/homebrew/bin/ollama"),
                args: vec!["rm".into(), "qwen3:8b".into()],
            },
        );
        assert_eq!(how(&cmd), "par « ollama rm qwen3:8b »");
        let hf = model(
            Tool::HuggingFace,
            "a/b",
            Removal::Trash(vec![PathBuf::from("/x")]),
        );
        assert_eq!(how(&hf), "à la corbeille");
        assert_eq!(details(&hf), "Hugging Face · GGUF · Q4_K_M");
    }

    #[test]
    fn several_models_need_the_list_checked() {
        let one = model(Tool::Loose, "a.gguf", Removal::Trash(vec![]));
        let mut plan = ModelPlan {
            models: vec![one.clone()],
            acknowledged: false,
        };
        assert!(plan.can_confirm());
        plan.models.push(one);
        assert!(!plan.can_confirm());
        plan.acknowledged = true;
        assert!(plan.can_confirm());
    }

    #[test]
    fn picks_follow_the_keys() {
        let inv = Inventory {
            models: vec![
                model(Tool::Ollama, "a", Removal::Trash(vec![])),
                model(Tool::Docker, "a", Removal::Trash(vec![])),
            ],
            duplicates: Vec::new(),
        };
        let picks: HashSet<String> = [key(&inv.models[1])].into();
        let chosen = picked(&inv, &picks);
        assert_eq!(chosen.len(), 1);
        assert_eq!(chosen[0].tool, Tool::Docker);
    }
}
