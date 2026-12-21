//! "Equipe e provedores": who is on the team and where their models come from.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, RichText};
use omnigent_engine::config::{Member, ProviderConfig, ProviderKind};
use omnigent_engine::{AppConfig, cli_agents, llm, secrets};

use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Members,
    Providers,
}

enum Fetch {
    Loading,
    Done(Vec<String>),
    Failed(String),
}

#[derive(Default)]
pub struct SettingsWindow {
    pub open: bool,
    tab: Tab,
    selected_member: Option<String>,
    selected_provider: Option<String>,
    key_input: String,
    stored_keys: HashMap<String, bool>,
    fetches: Arc<Mutex<HashMap<String, Fetch>>>,
    model_filter: String,
    only_free: bool,
    new_model: String,
    message: Option<(String, Color32)>,
}

impl SettingsWindow {
    pub fn show(&mut self, ctx: &egui::Context, config: &mut AppConfig, runtime: &tokio::runtime::Handle) {
        if !self.open {
            return;
        }
        let mut changed = self.collect_fetches(config);
        let mut open = self.open;
        egui::Window::new("Equipe e provedores").open(&mut open).default_size([860.0, 580.0]).min_width(640.0).show(
            ctx,
            |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.tab, Tab::Members, RichText::new("👥 Membros da equipe").strong());
                    ui.selectable_value(&mut self.tab, Tab::Providers, RichText::new("🔌 Provedores de IA").strong());
                });
                ui.separator();
                if let Some((message, color)) = &self.message {
                    ui.colored_label(*color, message);
                }
                changed |= match self.tab {
                    Tab::Members => self.members_tab(ui, config),
                    Tab::Providers => self.providers_tab(ui, config, runtime, ctx),
                };
            },
        );
        self.open = open;
        if changed && let Err(err) = config.save() {
            self.message = Some((format!("Não consegui salvar: {err:#}"), theme::ERROR));
        }
    }

    /// Merge finished model listings into the providers.
    fn collect_fetches(&mut self, config: &mut AppConfig) -> bool {
        let mut fetches = self.fetches.lock().unwrap_or_else(|p| p.into_inner());
        let finished: Vec<String> =
            fetches.iter().filter(|(_, f)| !matches!(f, Fetch::Loading)).map(|(id, _)| id.clone()).collect();
        let mut changed = false;
        for id in finished {
            match fetches.remove(&id) {
                Some(Fetch::Done(models)) => {
                    if let Some(provider) = config.providers.iter_mut().find(|p| p.id == id) {
                        let count = models.len();
                        for model in models {
                            if !provider.models.contains(&model) {
                                provider.models.push(model);
                            }
                        }
                        provider.models.retain(|m| !m.is_empty() || provider.kind == ProviderKind::Codex);
                        provider.models.sort();
                        self.message = Some((format!("{}: {count} modelos encontrados.", provider.name), theme::OK));
                        changed = true;
                    }
                }
                Some(Fetch::Failed(error)) => {
                    self.message = Some((format!("Não consegui listar os modelos: {error}"), theme::ERROR));
                }
                _ => {}
            }
        }
        changed
    }

    // -----------------------------------------------------------------------
    // Members
    // -----------------------------------------------------------------------

    fn members_tab(&mut self, ui: &mut egui::Ui, config: &mut AppConfig) -> bool {
        let mut changed = false;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(220.0);
                egui::ScrollArea::vertical().id_salt("member_list").max_height(440.0).show(ui, |ui| {
                    for member in &config.members {
                        let lead = config.default_lead.as_deref() == Some(member.id.as_str());
                        let label = format!("{}{}", if lead { "👑 " } else { "" }, member.name);
                        let selected = self.selected_member.as_deref() == Some(member.id.as_str());
                        if ui
                            .selectable_label(selected, RichText::new(label).color(theme::member_color(&member.id)))
                            .clicked()
                        {
                            self.selected_member = Some(member.id.clone());
                        }
                    }
                });
                ui.add_space(6.0);
                if ui.button("+ Adicionar membro").clicked() {
                    let provider = config
                        .providers
                        .iter()
                        .find(|p| p.enabled)
                        .cloned()
                        .unwrap_or_else(|| config.providers[0].clone());
                    let id = config.unique_member_id("novo membro");
                    config.members.push(Member {
                        id: id.clone(),
                        name: "Novo membro".into(),
                        role: "Engenheiro(a)".into(),
                        provider: provider.id.clone(),
                        model: provider.models.first().cloned().unwrap_or_default(),
                        persona: String::new(),
                    });
                    self.selected_member = Some(id);
                    changed = true;
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                let Some(id) = self.selected_member.clone() else {
                    ui.label(RichText::new("Escolha um membro à esquerda ou adicione um novo.").color(theme::MUTED));
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(
                            "Cada membro é um modelo de IA com nome e função. Ex.: Opus (Claude Code) como chefe, \
                             Codex para implementação, DeepSeek para revisão, um modelo gratuito do OpenRouter para testes.",
                        )
                        .color(theme::MUTED),
                    );
                    return;
                };
                changed |= member_editor(ui, config, &id, &mut self.selected_member);
            });
        });
        changed
    }

    // -----------------------------------------------------------------------
    // Providers
    // -----------------------------------------------------------------------

    fn providers_tab(
        &mut self,
        ui: &mut egui::Ui,
        config: &mut AppConfig,
        runtime: &tokio::runtime::Handle,
        ctx: &egui::Context,
    ) -> bool {
        let mut changed = false;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(220.0);
                egui::ScrollArea::vertical().id_salt("provider_list").max_height(440.0).show(ui, |ui| {
                    for provider in &config.providers {
                        let selected = self.selected_provider.as_deref() == Some(provider.id.as_str());
                        let mut text = RichText::new(&provider.name);
                        if !provider.enabled {
                            text = text.color(theme::MUTED);
                        }
                        if ui.selectable_label(selected, text).clicked() {
                            self.selected_provider = Some(provider.id.clone());
                            self.key_input.clear();
                            self.model_filter.clear();
                        }
                    }
                });
                ui.add_space(6.0);
                if ui.button("+ Provedor personalizado").clicked() {
                    let id = config.unique_provider_id("personalizado");
                    config.providers.push(ProviderConfig {
                        id: id.clone(),
                        name: "Provedor personalizado".into(),
                        kind: ProviderKind::OpenAiCompatible,
                        base_url: "https://".into(),
                        api_key_env: String::new(),
                        models: Vec::new(),
                        command: String::new(),
                        enabled: true,
                        needs_key: true,
                        notes: "Qualquer endpoint compatível com a API da OpenAI.".into(),
                    });
                    self.selected_provider = Some(id);
                    changed = true;
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                let Some(id) = self.selected_provider.clone() else {
                    ui.label(RichText::new("Escolha um provedor à esquerda.").color(theme::MUTED));
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(
                            "Assinaturas (Claude Code, Codex) usam o login das CLIs oficiais instaladas no computador. \
                             APIs pedem uma chave, guardada no Gerenciador de Credenciais do Windows.",
                        )
                        .color(theme::MUTED),
                    );
                    return;
                };
                changed |= self.provider_editor(ui, config, &id, runtime, ctx);
            });
        });
        changed
    }

    fn provider_editor(
        &mut self,
        ui: &mut egui::Ui,
        config: &mut AppConfig,
        id: &str,
        runtime: &tokio::runtime::Handle,
        ctx: &egui::Context,
    ) -> bool {
        let in_use: Vec<String> = config.members.iter().filter(|m| m.provider == id).map(|m| m.name.clone()).collect();
        let Some(index) = config.providers.iter().position(|p| p.id == id) else {
            self.selected_provider = None;
            return false;
        };
        let mut changed = false;
        let mut remove = false;
        {
            let provider = &mut config.providers[index];
            egui::Grid::new("provider_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label("Nome");
                changed |= ui.text_edit_singleline(&mut provider.name).changed();
                ui.end_row();

                ui.label("Tipo");
                egui::ComboBox::from_id_salt("provider_kind").selected_text(provider.kind.label()).show_ui(ui, |ui| {
                    for kind in ProviderKind::ALL {
                        changed |= ui.selectable_value(&mut provider.kind, kind, kind.label()).changed();
                    }
                });
                ui.end_row();

                ui.label("Ativado");
                changed |= ui.checkbox(&mut provider.enabled, "").changed();
                ui.end_row();

                if provider.kind.is_cli() {
                    ui.label("Comando");
                    ui.horizontal(|ui| {
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(&mut provider.command)
                                    .hint_text(provider.kind.default_command())
                                    .desired_width(220.0),
                            )
                            .changed();
                        if ui.button("Verificar instalação").clicked() {
                            self.message = Some(match cli_agents::resolve_executable(&provider.command_or_default()) {
                                Ok(path) => (format!("Encontrado: {}", path.display()), theme::OK),
                                Err(err) => (format!("{err:#}. Instale a CLI e faça login nela."), theme::ERROR),
                            });
                        }
                    });
                    ui.end_row();
                } else {
                    ui.label("URL base");
                    changed |=
                        ui.add(egui::TextEdit::singleline(&mut provider.base_url).desired_width(360.0)).changed();
                    ui.end_row();

                    ui.label("Precisa de chave");
                    changed |= ui.checkbox(&mut provider.needs_key, "").changed();
                    ui.end_row();

                    ui.label("Chave de API");
                    ui.vertical(|ui| {
                        let stored = *self
                            .stored_keys
                            .entry(provider.id.clone())
                            .or_insert_with(|| secrets::has_stored_key(&provider.id));
                        let from_env = !provider.api_key_env.is_empty() && std::env::var(&provider.api_key_env).is_ok();
                        let status = if stored {
                            ("✔ chave salva no cofre do sistema", theme::OK)
                        } else if from_env {
                            ("✔ usando a variável de ambiente", theme::OK)
                        } else if provider.needs_key {
                            ("nenhuma chave configurada", theme::WARN)
                        } else {
                            ("não precisa de chave", theme::MUTED)
                        };
                        ui.colored_label(status.1, status.0);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.key_input)
                                    .password(true)
                                    .hint_text("cole a chave aqui")
                                    .desired_width(240.0),
                            );
                            if ui.button("Salvar chave").clicked() && !self.key_input.trim().is_empty() {
                                match secrets::store_api_key(&provider.id, &self.key_input) {
                                    Ok(()) => {
                                        self.stored_keys.insert(provider.id.clone(), true);
                                        self.message = Some(("Chave salva.".into(), theme::OK));
                                    }
                                    Err(err) => self.message = Some((format!("{err:#}"), theme::ERROR)),
                                }
                                self.key_input.clear();
                            }
                            if stored && ui.button("Remover").clicked() {
                                match secrets::delete_api_key(&provider.id) {
                                    Ok(()) => {
                                        self.stored_keys.insert(provider.id.clone(), false);
                                    }
                                    Err(err) => self.message = Some((format!("{err:#}"), theme::ERROR)),
                                }
                            }
                        });
                    });
                    ui.end_row();

                    ui.label("Variável de ambiente");
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut provider.api_key_env)
                                .hint_text("opcional")
                                .desired_width(240.0),
                        )
                        .changed();
                    ui.end_row();
                }
            });
            if !provider.notes.is_empty() {
                ui.label(RichText::new(&provider.notes).small().color(theme::MUTED));
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Modelos").strong());
                if !provider.kind.is_cli() {
                    let loading = self
                        .fetches
                        .lock()
                        .map(|f| matches!(f.get(&provider.id), Some(Fetch::Loading)))
                        .unwrap_or(false);
                    if loading {
                        ui.spinner();
                    } else if ui.button("⟳ Buscar modelos").clicked() {
                        self.fetch_models(provider, runtime, ctx);
                    }
                }
                ui.add(egui::TextEdit::singleline(&mut self.model_filter).hint_text("filtrar").desired_width(140.0));
                ui.checkbox(&mut self.only_free, "só gratuitos");
            });
            let filter = self.model_filter.to_lowercase();
            let mut remove_model: Option<String> = None;
            egui::ScrollArea::vertical().id_salt("models").max_height(180.0).show(ui, |ui| {
                for model in &provider.models {
                    if !filter.is_empty() && !model.to_lowercase().contains(&filter) {
                        continue;
                    }
                    if self.only_free && !is_free_model(model) {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(if model.is_empty() { "(padrão da conta)" } else { model }).monospace());
                        if ui.small_button("✖").on_hover_text("remover da lista").clicked() {
                            remove_model = Some(model.clone());
                        }
                    });
                }
            });
            if let Some(model) = remove_model {
                provider.models.retain(|m| *m != model);
                changed = true;
            }
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_model)
                        .hint_text("adicionar modelo manualmente")
                        .desired_width(260.0),
                );
                if ui.button("Adicionar").clicked() && !self.new_model.trim().is_empty() {
                    let model = self.new_model.trim().to_string();
                    if !provider.models.contains(&model) {
                        provider.models.push(model);
                        changed = true;
                    }
                    self.new_model.clear();
                }
            });

            ui.add_space(8.0);
            if !in_use.is_empty() {
                ui.label(RichText::new(format!("Usado por: {}", in_use.join(", "))).small().color(theme::MUTED));
            } else if ui.add(egui::Button::new(RichText::new("Remover provedor").color(theme::ERROR))).clicked() {
                remove = true;
            }
        }
        if remove {
            config.providers.remove(index);
            self.selected_provider = None;
            changed = true;
        }
        changed
    }

    fn fetch_models(&mut self, provider: &ProviderConfig, runtime: &tokio::runtime::Handle, ctx: &egui::Context) {
        let fetches = self.fetches.clone();
        let id = provider.id.clone();
        let base_url = provider.base_url.clone();
        let key = secrets::api_key(provider);
        let anthropic = provider.kind == ProviderKind::Anthropic;
        if let Ok(mut map) = fetches.lock() {
            map.insert(id.clone(), Fetch::Loading);
        }
        let ctx = ctx.clone();
        runtime.spawn(async move {
            let result = llm::list_models(&base_url, key.as_deref(), anthropic).await;
            if let Ok(mut map) = fetches.lock() {
                map.insert(
                    id,
                    match result {
                        Ok(models) => Fetch::Done(models),
                        Err(err) => Fetch::Failed(format!("{err:#}")),
                    },
                );
            }
            ctx.request_repaint();
        });
    }
}

fn is_free_model(model: &str) -> bool {
    let model = model.to_lowercase();
    model.ends_with(":free") || model.contains("-free") || model.contains("/free")
}

fn member_editor(ui: &mut egui::Ui, config: &mut AppConfig, id: &str, selected: &mut Option<String>) -> bool {
    let Some(index) = config.members.iter().position(|m| m.id == id) else {
        *selected = None;
        return false;
    };
    let providers = config.providers.clone();
    let mut changed = false;
    let mut remove = false;
    let mut make_lead = config.default_lead.as_deref() == Some(id);
    let was_lead = make_lead;
    {
        let member = &mut config.members[index];
        egui::Grid::new("member_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label("Nome");
            changed |= ui.text_edit_singleline(&mut member.name).changed();
            ui.end_row();

            ui.label("Identificador");
            ui.label(RichText::new(&member.id).monospace().color(theme::MUTED));
            ui.end_row();

            ui.label("Função");
            changed |=
                ui.add(egui::TextEdit::singleline(&mut member.role).hint_text("Ex.: Backend, QA, Arquiteto")).changed();
            ui.end_row();

            ui.label("Provedor");
            let current = providers.iter().find(|p| p.id == member.provider);
            egui::ComboBox::from_id_salt("member_provider")
                .width(280.0)
                .selected_text(current.map(|p| p.name.clone()).unwrap_or_else(|| "escolha…".into()))
                .show_ui(ui, |ui| {
                    for provider in &providers {
                        let label = if provider.enabled {
                            provider.name.clone()
                        } else {
                            format!("{} (desativado)", provider.name)
                        };
                        if ui.selectable_label(member.provider == provider.id, label).clicked()
                            && member.provider != provider.id
                        {
                            member.provider = provider.id.clone();
                            member.model = provider.models.first().cloned().unwrap_or_default();
                            changed = true;
                        }
                    }
                });
            ui.end_row();

            ui.label("Modelo");
            ui.horizontal(|ui| {
                let hint =
                    if current.is_some_and(|p| p.kind.is_cli()) { "vazio = padrão da conta" } else { "id do modelo" };
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut member.model).hint_text(hint).desired_width(220.0))
                    .changed();
                if let Some(provider) = current {
                    let filter = member.model.to_lowercase();
                    egui::ComboBox::from_id_salt("member_model").selected_text("lista").width(60.0).show_ui(ui, |ui| {
                        ui.set_min_width(320.0);
                        let mut shown = 0;
                        for model in &provider.models {
                            if shown > 400 {
                                break;
                            }
                            let matches = filter.is_empty()
                                || model.to_lowercase().contains(&filter)
                                || provider.models.iter().any(|m| m.to_lowercase() == filter);
                            if !matches {
                                continue;
                            }
                            shown += 1;
                            let label = if model.is_empty() { "(padrão da conta)" } else { model.as_str() };
                            if ui.selectable_label(member.model == *model, label).clicked() {
                                member.model = model.clone();
                                changed = true;
                            }
                        }
                        if provider.models.is_empty() {
                            ui.label("Sem modelos na lista. Em Provedores, use “Buscar modelos”.");
                        }
                    });
                }
            });
            ui.end_row();

            ui.label("Perfil / instruções");
            changed |= ui
                .add(
                    egui::TextEdit::multiline(&mut member.persona)
                        .hint_text("Pontos fortes, estilo de trabalho, o que evitar…")
                        .desired_rows(4)
                        .desired_width(360.0),
                )
                .changed();
            ui.end_row();

            ui.label("Chefe padrão");
            ui.checkbox(&mut make_lead, "👑 sugerir como chefe em novas sessões");
            ui.end_row();
        });
        if let Some(provider) = current_provider(&providers, &member.provider) {
            let note = if provider.kind.is_cli() {
                "Agente de CLI: usa as próprias ferramentas (arquivos, terminal, web) e a sua assinatura."
            } else {
                "Agente de API: trabalha com as ferramentas do Omnigent (arquivos, terminal, busca, web, mensagens ao time)."
            };
            ui.label(RichText::new(note).small().color(theme::MUTED));
        }
        ui.add_space(8.0);
        if ui.add(egui::Button::new(RichText::new("Remover membro").color(theme::ERROR))).clicked() {
            remove = true;
        }
    }
    if make_lead != was_lead {
        config.default_lead = if make_lead { Some(id.to_string()) } else { None };
        changed = true;
    }
    if remove {
        config.members.remove(index);
        if config.default_lead.as_deref() == Some(id) {
            config.default_lead = None;
        }
        *selected = None;
        changed = true;
    }
    changed
}

fn current_provider<'a>(providers: &'a [ProviderConfig], id: &str) -> Option<&'a ProviderConfig> {
    providers.iter().find(|p| p.id == id)
}
