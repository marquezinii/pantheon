//! The main window: sessions on the left, the team channel in the middle,
//! the team and its task board on the right.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, RichText};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use pantheon_engine::agent::DefaultBackend;
use pantheon_engine::model::{Author, Autonomy, FeedItem, FeedKind, RunState, Session, TaskStatus};
use pantheon_engine::{AppConfig, Team, store};
use tokio::task::JoinHandle;

use crate::settings::SettingsWindow;
use crate::theme;

type SharedSession = Arc<Mutex<Session>>;

pub struct PantheonApp {
    runtime: tokio::runtime::Handle,
    config: AppConfig,
    sessions: Vec<SharedSession>,
    selected: Option<String>,
    running: HashMap<String, (Arc<Team>, JoinHandle<()>)>,
    composer: String,
    markdown: CommonMarkCache,
    logo: Option<egui::TextureHandle>,
    guardian: Option<crate::mascot::Guardian>,
    settings: SettingsWindow,
    new_session: Option<NewSessionDraft>,
    show_tool_steps: bool,
    load_error: Option<String>,
}

struct NewSessionDraft {
    title: String,
    workspace: String,
    lead: String,
    members: Vec<String>,
    autonomy: Autonomy,
    max_rounds: u32,
    error: Option<String>,
}

fn lock(session: &SharedSession) -> std::sync::MutexGuard<'_, Session> {
    session.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl PantheonApp {
    pub fn new(cc: &eframe::CreationContext<'_>, runtime: tokio::runtime::Handle) -> Self {
        theme::apply(&cc.egui_ctx);
        let (config, load_error) = match AppConfig::load() {
            Ok(config) => (config, None),
            Err(err) => (AppConfig::first_run(), Some(format!("Não consegui ler a configuração: {err:#}"))),
        };
        let sessions: Vec<SharedSession> =
            store::load_sessions().into_iter().map(|s| Arc::new(Mutex::new(s))).collect();
        let selected = sessions.first().map(|s| lock(s).id.clone());
        let logo = load_logo(&cc.egui_ctx);
        let guardian = crate::mascot::Guardian::load(&cc.egui_ctx);
        let mut app = PantheonApp {
            runtime,
            settings: SettingsWindow::default(),
            config,
            sessions,
            selected,
            running: HashMap::new(),
            composer: String::new(),
            markdown: CommonMarkCache::default(),
            logo,
            guardian,
            new_session: None,
            show_tool_steps: true,
            load_error,
        };
        if app.config.members.is_empty() {
            app.settings.open = true;
        }
        app
    }

    fn current(&self) -> Option<SharedSession> {
        let id = self.selected.as_ref()?;
        self.sessions.iter().find(|s| lock(s).id == *id).cloned()
    }

    fn start_run(&mut self, ctx: &egui::Context, session: SharedSession) {
        let id = lock(&session).id.clone();
        if self.running.contains_key(&id) {
            return;
        }
        lock(&session).run_state = RunState::Planning;
        let notify_ctx = ctx.clone();
        let team = Team::new(
            session,
            self.config.clone(),
            Arc::new(DefaultBackend),
            Arc::new(move || notify_ctx.request_repaint()),
            true,
        );
        let handle = self.runtime.spawn(team.clone().handle_turn());
        self.running.insert(id, (team, handle));
    }

    fn send(&mut self, ctx: &egui::Context) {
        let text = self.composer.trim().to_string();
        if text.is_empty() {
            return;
        }
        let Some(session) = self.current() else { return };
        {
            let mut guard = lock(&session);
            let id = guard.post(Author::User, FeedKind::Chat, text);
            guard.unread_by_lead.push(id);
            let _ = store::save_session(&guard);
        }
        self.composer.clear();
        self.start_run(ctx, session);
    }

    fn stop(&mut self, session_id: &str) {
        if let Some((team, _)) = self.running.get(session_id) {
            team.cancel();
        }
    }

    /// Forget finished runs; restart any session that still has unread user messages.
    fn reap_runs(&mut self, ctx: &egui::Context) {
        let finished: Vec<String> =
            self.running.iter().filter(|(_, (_, handle))| handle.is_finished()).map(|(id, _)| id.clone()).collect();
        for id in finished {
            let Some((team, _)) = self.running.remove(&id) else { continue };
            if team.is_cancelled() {
                continue;
            }
            if let Some(session) = self.sessions.iter().find(|s| lock(s).id == id).cloned() {
                let pending = {
                    let mut guard = lock(&session);
                    if guard.unread_by_lead.is_empty() {
                        guard.run_state = RunState::Idle;
                        false
                    } else {
                        true
                    }
                };
                if pending {
                    self.start_run(ctx, session);
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Top bar
    // -----------------------------------------------------------------------

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top_bar")
            .frame(egui::Frame::new().fill(theme::BG).inner_margin(egui::Margin::symmetric(12, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(logo) = &self.logo {
                        ui.add(egui::Image::new((logo.id(), logo_size(logo, 22.0))));
                    } else {
                        ui.label(RichText::new("Pantheon").strong().size(18.0).color(theme::TEXT));
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new("sua equipe de engenharia de IAs").color(theme::MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("⚙ Equipe e provedores").clicked() {
                            self.settings.open = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(RichText::new("+ Nova sessão").color(theme::ON_BRAND))
                                    .fill(theme::BRAND),
                            )
                            .clicked()
                        {
                            self.open_new_session();
                        }
                    });
                });
            });
    }

    fn open_new_session(&mut self) {
        let lead = self
            .config
            .default_lead
            .clone()
            .filter(|id| self.config.member(id).is_some())
            .or_else(|| self.config.members.first().map(|m| m.id.clone()))
            .unwrap_or_default();
        let workspace = self
            .config
            .last_workspace
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        self.new_session = Some(NewSessionDraft {
            title: String::new(),
            workspace,
            lead,
            members: self.config.members.iter().map(|m| m.id.clone()).collect(),
            autonomy: Autonomy::Full,
            max_rounds: 4,
            error: None,
        });
    }

    // -----------------------------------------------------------------------
    // Left: sessions
    // -----------------------------------------------------------------------

    fn sessions_panel(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("sessions")
            .resizable(true)
            .default_size(230.0)
            .size_range(170.0..=380.0)
            .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(egui::Margin::same(10)))
            .show(ui, |ui| {
                ui.label(RichText::new("SESSÕES").small().strong().color(theme::MUTED));
                ui.add_space(4.0);
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    if self.sessions.is_empty() {
                        ui.label(
                            RichText::new("Nenhuma sessão ainda.\nCrie uma em “+ Nova sessão”.").color(theme::MUTED),
                        );
                    }
                    let mut archive: Option<String> = None;
                    for session in &self.sessions {
                        let guard = lock(session);
                        let selected = self.selected.as_deref() == Some(guard.id.as_str());
                        let busy = self.running.contains_key(&guard.id);
                        let folder = guard
                            .workspace
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| guard.workspace.display().to_string());
                        let fill = if selected { theme::BRAND_SOFT } else { theme::PANEL };
                        let response = egui::Frame::new()
                            .fill(fill)
                            .corner_radius(egui::CornerRadius::same(8))
                            .inner_margin(egui::Margin::symmetric(8, 6))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let dot = if busy { theme::BRAND } else { theme::BORDER };
                                    ui.label(RichText::new("●").color(dot));
                                    ui.label(RichText::new(&guard.title).strong().color(theme::TEXT));
                                });
                                ui.label(RichText::new(format!("📁 {folder}")).small().color(theme::MUTED));
                            })
                            .response
                            .interact(egui::Sense::click());
                        if response.clicked() {
                            self.selected = Some(guard.id.clone());
                        }
                        let id = guard.id.clone();
                        response.context_menu(|ui| {
                            if ui.button("Arquivar sessão").clicked() {
                                archive = Some(id.clone());
                                ui.close();
                            }
                        });
                        ui.add_space(2.0);
                    }
                    if let Some(id) = archive
                        && !self.running.contains_key(&id)
                    {
                        let _ = store::archive_session(&id);
                        self.sessions.retain(|s| lock(s).id != id);
                        if self.selected.as_deref() == Some(id.as_str()) {
                            self.selected = self.sessions.first().map(|s| lock(s).id.clone());
                        }
                    }
                });
            });
    }

    // -----------------------------------------------------------------------
    // Right: team and task board
    // -----------------------------------------------------------------------

    fn team_panel(&mut self, ui: &mut egui::Ui, session: &SharedSession) {
        let busy = self.running.contains_key(&lock(session).id);
        egui::Panel::right("team")
            .resizable(true)
            .default_size(320.0)
            .size_range(240.0..=520.0)
            .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(egui::Margin::same(10)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    let mut guard = lock(session);
                    ui.label(RichText::new("CHEFE DA SESSÃO").small().strong().color(theme::MUTED));
                    let lead_name =
                        self.config.member(&guard.lead).map(|m| m.display()).unwrap_or_else(|| guard.lead.clone());
                    ui.add_enabled_ui(!busy, |ui| {
                        egui::ComboBox::from_id_salt("lead_picker")
                            .width(ui.available_width())
                            .selected_text(format!("👑 {lead_name}"))
                            .show_ui(ui, |ui| {
                                let members = guard.members.clone();
                                for id in members {
                                    let label = self.config.member(&id).map(|m| m.display()).unwrap_or(id.clone());
                                    if ui.selectable_label(guard.lead == id, label).clicked() {
                                        guard.lead = id.clone();
                                        let _ = store::save_session(&guard);
                                    }
                                }
                            });
                    })
                    .response
                    .on_disabled_hover_text("Dá para trocar o chefe quando o time estiver ocioso.");
                    ui.label(
                        RichText::new("Responsável por planejar, dividir, revisar e responder pelo resultado.")
                            .small()
                            .color(theme::MUTED),
                    );

                    ui.add_space(10.0);
                    ui.label(RichText::new("EQUIPE").small().strong().color(theme::MUTED));
                    for id in guard.members.clone() {
                        let member = self.config.member(&id);
                        let name = member.map(|m| m.name.clone()).unwrap_or_else(|| format!("{id} (removido)"));
                        let role = member.map(|m| m.role.clone()).unwrap_or_default();
                        let model = member.map(|m| m.model.clone()).unwrap_or_default();
                        let provider = member
                            .and_then(|m| self.config.provider(&m.provider))
                            .map(|p| p.name.clone())
                            .unwrap_or_default();
                        egui::Frame::new()
                            .fill(theme::CARD)
                            .corner_radius(egui::CornerRadius::same(8))
                            .inner_margin(egui::Margin::symmetric(8, 6))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    if id == guard.lead {
                                        ui.label("👑");
                                    }
                                    ui.label(RichText::new(&name).strong().color(theme::member_color(&id)));
                                    if !role.is_empty() {
                                        ui.label(RichText::new(&role).small().color(theme::MUTED));
                                    }
                                });
                                let model_text =
                                    if model.is_empty() { provider.clone() } else { format!("{provider} · {model}") };
                                ui.label(RichText::new(model_text).small().color(theme::MUTED));
                                if let Some(activity) = guard.activity.get(&id) {
                                    ui.horizontal(|ui| {
                                        ui.spinner();
                                        ui.label(
                                            RichText::new(pantheon_engine::util::truncate_end(activity, 90))
                                                .small()
                                                .color(theme::TEXT),
                                        );
                                    });
                                }
                            });
                        ui.add_space(2.0);
                    }

                    ui.add_space(10.0);
                    ui.label(RichText::new("QUADRO DE TAREFAS").small().strong().color(theme::MUTED));
                    if guard.tasks.is_empty() {
                        ui.label(RichText::new("O chefe ainda não distribuiu tarefas.").small().color(theme::MUTED));
                    }
                    for task in guard.tasks.iter().rev() {
                        let color = status_color(task.status);
                        egui::Frame::new()
                            .fill(theme::CARD)
                            .stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.5)))
                            .corner_radius(egui::CornerRadius::same(8))
                            .inner_margin(egui::Margin::symmetric(8, 6))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&task.id).monospace().color(theme::MUTED));
                                    theme::chip(ui, task.status.label(), color);
                                    if task.attempts > 0 {
                                        theme::chip(ui, &format!("retrabalho {}", task.attempts), theme::WARN);
                                    }
                                });
                                ui.label(RichText::new(&task.title).color(theme::TEXT));
                                let who = self
                                    .config
                                    .member(&task.assignee)
                                    .map(|m| m.name.clone())
                                    .unwrap_or_else(|| task.assignee.clone());
                                ui.label(
                                    RichText::new(format!("→ {who}"))
                                        .small()
                                        .color(theme::member_color(&task.assignee)),
                                );
                                if !task.files.is_empty() {
                                    ui.label(
                                        RichText::new(format!("📄 {}", task.files.join(", ")))
                                            .small()
                                            .color(theme::MUTED),
                                    );
                                }
                                egui::CollapsingHeader::new(RichText::new("detalhes").small())
                                    .id_salt(("task_details", &task.id))
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(&task.description).small());
                                        if let Some(feedback) = &task.feedback {
                                            ui.label(
                                                RichText::new(format!("Feedback do chefe: {feedback}"))
                                                    .small()
                                                    .color(theme::WARN),
                                            );
                                        }
                                    });
                            });
                        ui.add_space(2.0);
                    }
                });
            });
    }

    // -----------------------------------------------------------------------
    // Middle: the team channel and the composer
    // -----------------------------------------------------------------------

    fn composer(&mut self, ui: &mut egui::Ui, session: &SharedSession) {
        let (busy_run, state, session_id) = {
            let guard = lock(session);
            (self.running.contains_key(&guard.id), guard.run_state, guard.id.clone())
        };
        egui::Panel::bottom("composer")
            .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(egui::Margin::same(10)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if busy_run {
                        match &self.guardian {
                            Some(guardian) => {
                                guardian.show(ui, 22.0, true);
                            }
                            None => {
                                ui.spinner();
                            }
                        }
                        ui.label(RichText::new(format!("Equipe: {}", state.label())).color(theme::BRAND));
                        if ui.button("⏹ Parar").clicked() {
                            self.stop(&session_id);
                        }
                    } else {
                        ui.label(RichText::new("Equipe ociosa").color(theme::MUTED));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.checkbox(&mut self.show_tool_steps, "mostrar passos das ferramentas");
                    });
                });
                let hint = if busy_run {
                    "Mande algo para o chefe: ele lê na próxima revisão…"
                } else {
                    "Dê uma tarefa para a equipe (Enter envia, Shift+Enter quebra linha)…"
                };
                let mut send = false;
                ui.horizontal(|ui| {
                    let edit = egui::TextEdit::multiline(&mut self.composer)
                        .hint_text(hint)
                        .desired_rows(3)
                        .desired_width(ui.available_width() - 90.0)
                        .return_key(egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::Enter));
                    let response = ui.add(edit);
                    if response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift) {
                        send = true;
                    }
                    let button = egui::Button::new(RichText::new("Enviar").strong().color(theme::ON_BRAND))
                        .fill(theme::BRAND)
                        .min_size(egui::vec2(80.0, 56.0));
                    if ui.add(button).clicked() {
                        send = true;
                    }
                });
                if send {
                    let ctx = ui.ctx().clone();
                    self.send(&ctx);
                }
            });
    }

    fn feed(&mut self, ui: &mut egui::Ui, session: &SharedSession) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG).inner_margin(egui::Margin::symmetric(16, 10)))
            .show(ui, |ui| {
                let guard = lock(session);
                ui.horizontal(|ui| {
                    ui.heading(RichText::new(&guard.title).color(theme::TEXT));
                    theme::chip(
                        ui,
                        match guard.autonomy {
                            Autonomy::Full => "autonomia total",
                            Autonomy::Workspace => "restrita à pasta",
                        },
                        theme::MUTED,
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("📁 {}", guard.workspace.display())).small().color(theme::MUTED));
                    if ui.small_button("abrir pasta").clicked() {
                        open_folder(&guard.workspace);
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
                    if guard.feed.is_empty() {
                        ui.add_space(40.0);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new("Dê a primeira tarefa para a equipe.").size(16.0).color(theme::TEXT));
                            ui.label(
                                RichText::new(
                                    "Ex.: “Façam uma rodada de caça a bugs no módulo de pagamentos e corrijam o que acharem.”",
                                )
                                .color(theme::MUTED),
                            );
                        });
                    }
                    for item in &guard.feed {
                        if item.kind == FeedKind::Tool && !self.show_tool_steps {
                            continue;
                        }
                        feed_item(ui, &mut self.markdown, &self.config, &guard, item);
                    }
                    ui.add_space(8.0);
                });
            });
    }

    // -----------------------------------------------------------------------
    // New session dialog
    // -----------------------------------------------------------------------

    fn new_session_window(&mut self, ctx: &egui::Context) {
        let Some(draft) = &mut self.new_session else { return };
        let mut open = true;
        let mut create = false;
        egui::Window::new("Nova sessão")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                egui::Grid::new("new_session_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("Título");
                    ui.add(
                        egui::TextEdit::singleline(&mut draft.title)
                            .hint_text("Ex.: Rodada de bugs")
                            .desired_width(300.0),
                    );
                    ui.end_row();

                    ui.label("Pasta do projeto");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut draft.workspace).desired_width(220.0));
                        if ui.button("Escolher…").clicked() {
                            let mut dialog = rfd::FileDialog::new();
                            if !draft.workspace.is_empty() {
                                dialog = dialog.set_directory(&draft.workspace);
                            }
                            if let Some(folder) = dialog.pick_folder() {
                                draft.workspace = folder.display().to_string();
                            }
                        }
                    });
                    ui.end_row();

                    ui.label("Chefe (modelo principal)");
                    let lead_text = self
                        .config
                        .member(&draft.lead)
                        .map(|m| format!("👑 {}", m.display()))
                        .unwrap_or_else(|| "escolha…".into());
                    egui::ComboBox::from_id_salt("new_lead").selected_text(lead_text).width(300.0).show_ui(ui, |ui| {
                        for member in &self.config.members {
                            ui.selectable_value(&mut draft.lead, member.id.clone(), member.display());
                        }
                    });
                    ui.end_row();

                    ui.label("Equipe");
                    ui.vertical(|ui| {
                        for member in &self.config.members {
                            let mut on = draft.members.contains(&member.id) || member.id == draft.lead;
                            let label = format!("{} — {}", member.display(), member.role);
                            if ui.add_enabled(member.id != draft.lead, egui::Checkbox::new(&mut on, label)).changed() {
                                if on {
                                    draft.members.push(member.id.clone());
                                } else {
                                    draft.members.retain(|m| *m != member.id);
                                }
                            }
                        }
                        if self.config.members.is_empty() {
                            ui.label(RichText::new("Cadastre membros em “Equipe e provedores”.").color(theme::WARN));
                        }
                    });
                    ui.end_row();

                    ui.label("Autonomia");
                    ui.vertical(|ui| {
                        ui.radio_value(&mut draft.autonomy, Autonomy::Full, Autonomy::Full.label());
                        ui.radio_value(&mut draft.autonomy, Autonomy::Workspace, Autonomy::Workspace.label())
                            .on_hover_text(
                                "Ferramentas de arquivo só escrevem dentro da pasta. O Codex usa o sandbox dele; \
                                 comandos de terminal dos agentes de API não são isolados.",
                            );
                    });
                    ui.end_row();

                    ui.label("Rodadas de revisão");
                    ui.add(egui::Slider::new(&mut draft.max_rounds, 1..=10));
                    ui.end_row();
                });
                if let Some(error) = &draft.error {
                    ui.colored_label(theme::ERROR, error);
                }
                ui.add_space(6.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new(RichText::new("Criar sessão").color(theme::ON_BRAND)).fill(theme::BRAND))
                        .clicked()
                    {
                        create = true;
                    }
                });
            });
        if create {
            self.create_session();
        } else if !open {
            self.new_session = None;
        }
    }

    fn create_session(&mut self) {
        let Some(draft) = &mut self.new_session else { return };
        let workspace = PathBuf::from(draft.workspace.trim());
        if !workspace.is_dir() {
            draft.error = Some("Escolha uma pasta que exista.".into());
            return;
        }
        if self.config.member(&draft.lead).is_none() {
            draft.error = Some("Escolha quem é o chefe da sessão.".into());
            return;
        }
        let title = if draft.title.trim().is_empty() {
            workspace.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Sessão".into())
        } else {
            draft.title.trim().to_string()
        };
        let members: Vec<String> = draft.members.iter().filter(|m| self.config.member(m).is_some()).cloned().collect();
        let mut session = Session::new(title, workspace.clone(), draft.lead.clone(), members);
        session.autonomy = draft.autonomy;
        session.max_rounds = draft.max_rounds;
        let _ = store::save_session(&session);
        self.config.default_lead = Some(draft.lead.clone());
        self.config.last_workspace = Some(workspace);
        let _ = self.config.save();
        self.selected = Some(session.id.clone());
        self.sessions.insert(0, Arc::new(Mutex::new(session)));
        self.new_session = None;
    }
}

impl eframe::App for PantheonApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.reap_runs(&ctx);
        if !self.running.is_empty() {
            // Spinners and elapsed state keep moving even without engine events.
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }

        self.top_bar(ui);
        self.sessions_panel(ui);
        if let Some(session) = self.current() {
            self.team_panel(ui, &session);
            self.composer(ui, &session);
            self.feed(ui, &session);
        } else {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::BG)).show(ui, |ui| {
                ui.add_space(80.0);
                ui.vertical_centered(|ui| {
                    if let Some(guardian) = &self.guardian {
                        guardian.show(ui, 132.0, true);
                        ui.add_space(8.0);
                    } else if let Some(logo) = &self.logo {
                        ui.add(egui::Image::new((logo.id(), logo_size(logo, 72.0))));
                        ui.add_space(12.0);
                    }
                    ui.label(RichText::new("Bem-vindo ao Pantheon").size(24.0).strong().color(theme::TEXT));
                    ui.label(
                        RichText::new(
                            "Monte uma equipe com Claude Code, Codex, DeepSeek, Grok, Gemini, modelos gratuitos do \
                             OpenRouter e do OpenCode… escolha o chefe e dê uma tarefa.",
                        )
                        .color(theme::MUTED),
                    );
                    ui.add_space(12.0);
                    if ui
                        .add(
                            egui::Button::new(RichText::new("+ Nova sessão").color(theme::ON_BRAND)).fill(theme::BRAND),
                        )
                        .clicked()
                    {
                        self.open_new_session();
                    }
                    if ui.button("⚙ Configurar equipe e provedores").clicked() {
                        self.settings.open = true;
                    }
                    if let Some(error) = &self.load_error {
                        ui.colored_label(theme::ERROR, error);
                    }
                });
            });
        }

        self.new_session_window(&ctx);
        self.settings.show(&ctx, &mut self.config, &self.runtime);
    }
}

fn status_color(status: TaskStatus) -> Color32 {
    match status {
        TaskStatus::Pending => theme::MUTED,
        TaskStatus::Running => theme::BRAND,
        TaskStatus::Done => theme::INFO,
        TaskStatus::Approved => theme::OK,
        TaskStatus::Failed => theme::ERROR,
        TaskStatus::Cancelled => theme::MUTED,
    }
}

fn feed_item(
    ui: &mut egui::Ui,
    markdown: &mut CommonMarkCache,
    config: &AppConfig,
    session: &Session,
    item: &FeedItem,
) {
    let time = item.at.with_timezone(&chrono::Local).format("%H:%M").to_string();
    let (name, name_color) = match &item.author {
        Author::User => ("Você".to_string(), theme::TEXT),
        Author::System => ("Pantheon".to_string(), theme::MUTED),
        Author::Member(id) => {
            (config.member(id).map(|m| m.name.clone()).unwrap_or_else(|| id.clone()), theme::member_color(id))
        }
    };
    match item.kind {
        FeedKind::Tool => {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(14.0);
                ui.label(RichText::new(format!("🔧 {name}")).small().color(name_color.gamma_multiply(0.8)));
                ui.label(RichText::new(&item.text).small().monospace().color(theme::MUTED));
            });
            return;
        }
        FeedKind::Info => {
            ui.add_space(4.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(&item.text).small().italics().color(theme::MUTED));
            });
            ui.add_space(4.0);
            return;
        }
        _ => {}
    }
    let (badge, accent) = match item.kind {
        FeedKind::Plan => (Some("PLANO"), theme::BRAND),
        FeedKind::Debate => (Some("DEBATE"), theme::INFO),
        FeedKind::Decision => (Some("DECISÃO"), theme::BRAND),
        FeedKind::Task => (Some("TAREFA"), theme::INFO),
        FeedKind::Review => (Some("REVISÃO"), theme::WARN),
        FeedKind::Final => (Some("RELATÓRIO FINAL"), theme::OK),
        FeedKind::Error => (Some("ERRO"), theme::ERROR),
        _ => (None, theme::BORDER),
    };
    let fill = match item.author {
        Author::User => theme::BRAND_SOFT,
        _ if item.kind == FeedKind::Error => Color32::from_rgb(0x2a, 0x17, 0x19),
        _ => theme::CARD,
    };
    ui.add_space(4.0);
    egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, accent.gamma_multiply(0.45)))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if matches!(&item.author, Author::Member(id) if *id == session.lead) {
                    ui.label("👑");
                }
                ui.label(RichText::new(&name).strong().color(name_color));
                if let Some(badge) = badge {
                    theme::chip(ui, badge, accent);
                }
                if let Some(task) = &item.task_id {
                    ui.label(RichText::new(task).small().monospace().color(theme::MUTED));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(time).small().color(theme::MUTED));
                });
            });
            // Task deliveries can be long; keep the first lines visible and fold the rest.
            let long = item.kind == FeedKind::Task && item.text.lines().count() > 14;
            if long {
                let mut lines = item.text.lines();
                let head: Vec<&str> = lines.by_ref().take(3).collect();
                CommonMarkViewer::new().show(ui, markdown, &head.join("\n"));
                egui::CollapsingHeader::new(RichText::new("ver relatório completo").small())
                    .id_salt(("feed_full", item.id))
                    .show(ui, |ui| {
                        CommonMarkViewer::new().show(ui, markdown, &item.text);
                    });
            } else {
                CommonMarkViewer::new().show(ui, markdown, &item.text);
            }
        });
}

fn open_folder(path: &std::path::Path) {
    let opener = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(opener).arg(path).spawn();
}

/// The horizontal logo scaled to `height`, keeping its aspect ratio.
fn logo_size(logo: &egui::TextureHandle, height: f32) -> egui::Vec2 {
    let size = logo.resolution_vec2();
    egui::vec2(size.x * height / size.y, height)
}

fn load_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let image = image::load_from_memory(include_bytes!("../assets/logo.png")).ok()?.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    Some(ctx.load_texture("pantheon_logo", color, egui::TextureOptions::LINEAR))
}
