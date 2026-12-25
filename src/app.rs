use crate::api::{spawn_demo_stream, spawn_gemini_stream, ApiMessage, StreamEvent, TabStreamEvent};
use crate::config::{Config, AVAILABLE_MODELS};
use crate::git::GitInfo;
use crate::theme::{Theme, ThemeKind};
use ratatui::layout::Rect;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
    System,
}

#[derive(Debug, Clone)]
pub struct Message {
    pub role: Role,
    pub text: String,
    pub model: Option<String>,
    pub elapsed_secs: Option<f32>,
    pub is_error: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct SlashCommand {
    pub name: &'static str,
    pub arg_hint: &'static str,
    pub desc: &'static str,
}

pub const SLASH_COMMANDS: &[SlashCommand] = &[
    SlashCommand { name: "/tab", arg_hint: "[cmd]", desc: "new, close, restore, or rename <name>" },
    SlashCommand { name: "/close", arg_hint: "", desc: "Close current tab (Ctrl+X)" },
    SlashCommand { name: "/model", arg_hint: "", desc: "Switch Gemini model (Ctrl+K)" },
    SlashCommand { name: "/theme", arg_hint: "", desc: "Cycle color theme" },
    SlashCommand { name: "/motion", arg_hint: "", desc: "Toggle reduced motion" },
    SlashCommand { name: "/key", arg_hint: "<api_key>", desc: "Save Gemini API key (0600)" },
    SlashCommand { name: "/system", arg_hint: "<prompt>", desc: "Set or clear system instruction" },
    SlashCommand { name: "/new", arg_hint: "", desc: "Reset current tab conversation" },
    SlashCommand { name: "/clear", arg_hint: "", desc: "Clear visible messages (Ctrl+L)" },
    SlashCommand { name: "/demo", arg_hint: "", desc: "Toggle demo preview mode" },
    SlashCommand { name: "/export", arg_hint: "", desc: "Save tab chat to /tmp/gemini-tui-chat.md" },
    SlashCommand { name: "/help", arg_hint: "", desc: "Show commands & keybindings" },
    SlashCommand { name: "/quit", arg_hint: "", desc: "Exit gemini-tui (Ctrl+C)" },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    None,
    ModelPicker,
}

#[derive(Debug, Clone, Copy)]
pub struct TabHit {
    pub index: usize,
    pub area: Rect,
    pub close_area: Rect,
}

#[derive(Debug, Clone, Copy)]
pub enum ActionChipKind {
    NewTab,
    Models,
    Theme,
    KeyHint,
}

#[derive(Debug, Clone, Copy)]
pub struct ChipHit {
    pub area: Rect,
    pub kind: ActionChipKind,
}

pub struct Tab {
    pub id: u64,
    pub title: String,
    pub custom_title: bool,
    pub messages: Vec<Message>,
    pub input: String,
    pub cursor: usize,
    pub scroll: u16,
    pub max_scroll: u16,
    pub auto_scroll: bool,
    pub is_streaming: bool,
    pub stream_started: Option<Instant>,
    pub cancel_flag: Option<Arc<AtomicBool>>,
    pub total_tokens: u64,
    pub unread: bool,
}

impl Tab {
    pub fn new(id: u64, title: impl Into<String>) -> Self {
        Self {
            id,
            title: title.into(),
            custom_title: false,
            messages: Vec::new(),
            input: String::new(),
            cursor: 0,
            scroll: 0,
            max_scroll: 0,
            auto_scroll: true,
            is_streaming: false,
            stream_started: None,
            cancel_flag: None,
            total_tokens: 0,
            unread: false,
        }
    }

    pub fn derive_title_from(&mut self, text: &str) {
        if self.custom_title {
            return;
        }
        let clean: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if clean.is_empty() {
            return;
        }
        let mut chars = clean.chars();
        let truncated: String = chars.by_ref().take(18).collect();
        self.title = if chars.next().is_some() {
            format!("{}…", truncated.trim_end())
        } else {
            truncated
        };
    }

    pub fn stop_stream(&mut self) {
        if let Some(flag) = self.cancel_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        if self.is_streaming {
            self.is_streaming = false;
            let elapsed = self.stream_started.take().map(|s| s.elapsed().as_secs_f32());
            if let Some(last) = self.messages.last_mut() {
                if last.role == Role::Assistant {
                    last.elapsed_secs = elapsed;
                }
            }
        }
    }
}

pub struct App {
    pub config: Config,
    pub theme: Theme,
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
    pub closed_tabs: Vec<Tab>,
    next_tab_id: u64,
    pub demo_mode: bool,
    pub git_branch: Option<String>,
    pub cwd_label: String,
    pub overlay: Overlay,
    pub model_idx: usize,
    pub slash_idx: usize,
    pub toast: Option<(String, Instant)>,
    pub tick: u64,
    pub should_quit: bool,
    pub stream_tx: Sender<TabStreamEvent>,
    // Clickable UI hitboxes populated during render.
    pub tab_hits: Vec<TabHit>,
    pub new_tab_hit: Option<Rect>,
    pub jump_pill_hit: Option<Rect>,
    pub hero_chip_hits: Vec<ChipHit>,
}

impl App {
    pub fn new(config: Config, stream_tx: Sender<TabStreamEvent>) -> Self {
        let theme = Theme::from_kind(ThemeKind::from_name(&config.theme));
        let demo_mode = !config.has_key();
        let model_idx = AVAILABLE_MODELS
            .iter()
            .position(|(id, _)| *id == config.model)
            .unwrap_or(0);

        Self {
            config,
            theme,
            tabs: vec![Tab::new(1, "New chat")],
            active_tab: 0,
            closed_tabs: Vec::new(),
            next_tab_id: 2,
            demo_mode,
            git_branch: None,
            cwd_label: ".".to_string(),
            overlay: Overlay::None,
            model_idx,
            slash_idx: 0,
            toast: None,
            tick: 0,
            should_quit: false,
            stream_tx,
            tab_hits: Vec::new(),
            new_tab_hit: None,
            jump_pill_hit: None,
            hero_chip_hits: Vec::new(),
        }
    }

    pub fn current(&self) -> &Tab {
        &self.tabs[self.active_tab]
    }

    pub fn current_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active_tab]
    }

    pub fn any_streaming(&self) -> bool {
        self.tabs.iter().any(|t| t.is_streaming)
    }

    pub fn apply_git_info(&mut self, info: GitInfo) {
        self.git_branch = info.branch;
        self.cwd_label = info.cwd_label;
    }

    pub fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    pub fn active_toast(&self) -> Option<&str> {
        let (msg, at) = self.toast.as_ref()?;
        if at.elapsed().as_secs_f32() < 4.0 {
            Some(msg.as_str())
        } else {
            None
        }
    }

    // --- Tab management ---

    pub fn new_tab(&mut self) {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        self.tabs.push(Tab::new(id, "New chat"));
        self.active_tab = self.tabs.len() - 1;
        self.slash_idx = 0;
        self.set_toast(format!("Opened tab {}", self.tabs.len()));
    }

    pub fn select_tab(&mut self, idx: usize) {
        if idx < self.tabs.len() {
            self.active_tab = idx;
            self.tabs[idx].unread = false;
            self.slash_idx = 0;
        }
    }

    pub fn next_tab(&mut self) {
        if self.tabs.len() > 1 {
            let next = (self.active_tab + 1) % self.tabs.len();
            self.select_tab(next);
        }
    }

    pub fn prev_tab(&mut self) {
        if self.tabs.len() > 1 {
            let prev = if self.active_tab == 0 {
                self.tabs.len() - 1
            } else {
                self.active_tab - 1
            };
            self.select_tab(prev);
        }
    }

    pub fn close_tab(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        let mut tab = self.tabs.remove(idx);
        tab.stop_stream();
        let was_non_empty = !tab.messages.is_empty();
        let title = tab.title.clone();
        if was_non_empty {
            if self.closed_tabs.len() >= 10 {
                self.closed_tabs.remove(0);
            }
            self.closed_tabs.push(tab);
        }

        if self.tabs.is_empty() {
            let id = self.next_tab_id;
            self.next_tab_id += 1;
            self.tabs.push(Tab::new(id, "New chat"));
            self.active_tab = 0;
        } else if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        } else if idx < self.active_tab {
            self.active_tab -= 1;
        }
        self.tabs[self.active_tab].unread = false;
        self.slash_idx = 0;

        if was_non_empty {
            self.set_toast(format!("Closed \"{title}\" · Ctrl+Z to restore"));
        } else {
            self.set_toast("Closed empty tab");
        }
    }

    pub fn restore_closed_tab(&mut self) {
        let Some(mut tab) = self.closed_tabs.pop() else {
            self.set_toast("No closed tabs to restore");
            return;
        };
        tab.unread = false;
        let title = tab.title.clone();
        self.tabs.push(tab);
        self.active_tab = self.tabs.len() - 1;
        self.set_toast(format!("Restored \"{title}\""));
    }

    pub fn stop_all_streams(&mut self) {
        for t in &mut self.tabs {
            t.stop_stream();
        }
    }

    pub fn stop_current_stream(&mut self) {
        let was_streaming = self.current().is_streaming;
        self.current_mut().stop_stream();
        if was_streaming {
            self.set_toast("Stopped generation");
        }
    }

    // --- Input helpers ---

    pub fn slash_matches(&self) -> Vec<&'static SlashCommand> {
        let input = &self.current().input;
        if !input.starts_with('/') || input.contains('\n') || input.contains(' ') {
            return Vec::new();
        }
        let first_word = input.split_whitespace().next().unwrap_or("");
        SLASH_COMMANDS
            .iter()
            .filter(|c| c.name.starts_with(first_word))
            .collect()
    }

    pub fn input_is_secret(&self) -> bool {
        self.current().input.starts_with("/key ")
    }

    pub fn masked_input(&self) -> String {
        let input = &self.current().input;
        if let Some(rest) = input.strip_prefix("/key ") {
            format!("/key {}", "•".repeat(rest.chars().count()))
        } else {
            input.clone()
        }
    }

    pub fn insert_char(&mut self, ch: char) {
        let t = self.current_mut();
        t.input.insert(t.cursor, ch);
        t.cursor += ch.len_utf8();
        self.slash_idx = 0;
    }

    pub fn delete_back(&mut self) {
        let t = self.current_mut();
        if t.cursor == 0 {
            return;
        }
        let prev = prev_char_boundary(&t.input, t.cursor);
        t.input.drain(prev..t.cursor);
        t.cursor = prev;
        self.slash_idx = 0;
    }

    pub fn delete_word_back(&mut self) {
        let t = self.current_mut();
        if t.cursor == 0 {
            return;
        }
        let mut pos = t.cursor;
        while pos > 0 {
            let prev = prev_char_boundary(&t.input, pos);
            if !t.input[prev..pos].chars().all(|c| c.is_whitespace()) {
                break;
            }
            pos = prev;
        }
        while pos > 0 {
            let prev = prev_char_boundary(&t.input, pos);
            if t.input[prev..pos].chars().all(|c| c.is_whitespace()) {
                break;
            }
            pos = prev;
        }
        t.input.drain(pos..t.cursor);
        t.cursor = pos;
        self.slash_idx = 0;
    }

    pub fn move_left(&mut self) {
        let t = self.current_mut();
        if t.cursor > 0 {
            t.cursor = prev_char_boundary(&t.input, t.cursor);
        }
    }

    pub fn move_right(&mut self) {
        let t = self.current_mut();
        if t.cursor < t.input.len() {
            t.cursor = next_char_boundary(&t.input, t.cursor);
        }
    }

    pub fn move_home(&mut self) {
        let t = self.current_mut();
        let start = t.input[..t.cursor].rfind('\n').map(|i| i + 1).unwrap_or(0);
        t.cursor = start;
    }

    pub fn move_end(&mut self) {
        let t = self.current_mut();
        let end = t.input[t.cursor..]
            .find('\n')
            .map(|i| t.cursor + i)
            .unwrap_or(t.input.len());
        t.cursor = end;
    }

    pub fn clear_line_before_cursor(&mut self) {
        let t = self.current_mut();
        let start = t.input[..t.cursor].rfind('\n').map(|i| i + 1).unwrap_or(0);
        t.input.drain(start..t.cursor);
        t.cursor = start;
    }

    pub fn scroll_up(&mut self, amount: u16) {
        let t = self.current_mut();
        t.scroll = t.scroll.saturating_sub(amount);
        t.auto_scroll = t.scroll >= t.max_scroll;
    }

    pub fn scroll_down(&mut self, amount: u16) {
        let t = self.current_mut();
        t.scroll = t.scroll.saturating_add(amount).min(t.max_scroll);
        t.auto_scroll = t.scroll >= t.max_scroll;
    }

    pub fn jump_to_bottom(&mut self) {
        let t = self.current_mut();
        t.scroll = t.max_scroll;
        t.auto_scroll = true;
    }

    // --- Streaming ---

    pub fn on_stream_event(&mut self, ev: TabStreamEvent) {
        let Some(pos) = self.tabs.iter().position(|t| t.id == ev.tab_id) else {
            return;
        };
        let is_active = pos == self.active_tab;
        let model_fallback = self.config.model.clone();
        let tab = &mut self.tabs[pos];

        match ev.event {
            StreamEvent::Delta(chunk) => {
                if let Some(last) = tab.messages.last_mut() {
                    if last.role == Role::Assistant && !last.is_error {
                        last.text.push_str(&chunk);
                    }
                }
                if tab.auto_scroll {
                    tab.scroll = tab.max_scroll;
                }
            }
            StreamEvent::Tokens(tok) => {
                tab.total_tokens = tok;
            }
            StreamEvent::Error(err) => {
                tab.is_streaming = false;
                tab.cancel_flag = None;
                if !is_active {
                    tab.unread = true;
                }
                let elapsed = tab.stream_started.take().map(|s| s.elapsed().as_secs_f32());
                if let Some(last) = tab.messages.last_mut() {
                    if last.role == Role::Assistant && last.text.is_empty() {
                        last.text = err;
                        last.is_error = true;
                        last.elapsed_secs = elapsed;
                        return;
                    }
                }
                tab.messages.push(Message {
                    role: Role::Assistant,
                    text: err,
                    model: Some(model_fallback),
                    elapsed_secs: elapsed,
                    is_error: true,
                });
            }
            StreamEvent::Done => {
                tab.is_streaming = false;
                tab.cancel_flag = None;
                if !is_active {
                    tab.unread = true;
                }
                let elapsed = tab.stream_started.take().map(|s| s.elapsed().as_secs_f32());
                if let Some(last) = tab.messages.last_mut() {
                    if last.role == Role::Assistant {
                        last.elapsed_secs = elapsed;
                    }
                }
            }
        }
    }

    pub fn submit(&mut self) {
        let matches = self.slash_matches();
        if !matches.is_empty() {
            let idx = self.slash_idx.min(matches.len() - 1);
            let cmd = matches[idx];
            if !cmd.arg_hint.is_empty() && self.current().input.trim() == cmd.name {
                let t = self.current_mut();
                t.input = format!("{} ", cmd.name);
                t.cursor = t.input.len();
                self.slash_idx = 0;
                return;
            }
            if self.current().input.trim() != cmd.name {
                let t = self.current_mut();
                t.input = cmd.name.to_string();
                t.cursor = t.input.len();
            }
        }

        let text = self.current().input.trim().to_string();
        if text.is_empty() {
            return;
        }
        {
            let t = self.current_mut();
            t.input.clear();
            t.cursor = 0;
        }
        self.slash_idx = 0;

        if text.starts_with('/') {
            self.run_command(&text);
            return;
        }

        if self.current().is_streaming {
            self.set_toast("Tab is streaming — press Esc to stop or Ctrl+T for a new tab");
            return;
        }

        let model = self.config.model.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let tab_id;
        let history: Vec<ApiMessage>;

        {
            let t = self.current_mut();
            tab_id = t.id;
            if t.messages.is_empty() {
                t.derive_title_from(&text);
            }
            t.messages.push(Message {
                role: Role::User,
                text: text.clone(),
                model: None,
                elapsed_secs: None,
                is_error: false,
            });
            t.messages.push(Message {
                role: Role::Assistant,
                text: String::new(),
                model: Some(model.clone()),
                elapsed_secs: None,
                is_error: false,
            });
            t.auto_scroll = true;
            t.is_streaming = true;
            t.stream_started = Some(Instant::now());
            t.cancel_flag = Some(cancel.clone());

            history = t
                .messages
                .iter()
                .filter(|m| !m.is_error && !m.text.is_empty())
                .filter_map(|m| match m.role {
                    Role::User => Some(ApiMessage { role: "user", text: m.text.clone() }),
                    Role::Assistant => Some(ApiMessage { role: "model", text: m.text.clone() }),
                    Role::System => None,
                })
                .collect();
        }

        if self.demo_mode || !self.config.has_key() {
            spawn_demo_stream(tab_id, text, model, self.stream_tx.clone(), cancel);
            return;
        }

        spawn_gemini_stream(
            tab_id,
            self.config.api_key.clone().unwrap_or_default(),
            model,
            self.config.system_prompt.clone(),
            history,
            self.stream_tx.clone(),
            cancel,
        );
    }

    pub fn select_model(&mut self, idx: usize) {
        if let Some((id, _)) = AVAILABLE_MODELS.get(idx) {
            self.config.model = (*id).to_string();
            self.model_idx = idx;
            let _ = self.config.save();
            self.set_toast(format!("Model → {}", id));
        }
        self.overlay = Overlay::None;
    }

    pub fn activate_chip(&mut self, kind: ActionChipKind) {
        match kind {
            ActionChipKind::NewTab => self.new_tab(),
            ActionChipKind::Models => self.overlay = Overlay::ModelPicker,
            ActionChipKind::Theme => {
                let next = self.theme.kind.next();
                self.theme = Theme::from_kind(next);
                self.config.theme = next.name().to_string();
                let _ = self.config.save();
                self.set_toast(format!("Theme → {}", next.name()));
            }
            ActionChipKind::KeyHint => {
                let t = self.current_mut();
                t.input = "/key ".to_string();
                t.cursor = t.input.len();
            }
        }
    }

    fn run_command(&mut self, raw: &str) {
        let mut parts = raw.splitn(2, ' ');
        let cmd = parts.next().unwrap_or("");
        let arg = parts.next().map(str::trim).unwrap_or("");

        match cmd {
            "/quit" | "/exit" | "/q" => {
                self.stop_all_streams();
                self.should_quit = true;
            }
            "/tab" => {
                let mut sub = arg.splitn(2, ' ');
                let verb = sub.next().unwrap_or("");
                let rest = sub.next().map(str::trim).unwrap_or("");
                match verb {
                    "" | "new" => self.new_tab(),
                    "close" | "rm" | "del" => self.close_tab(self.active_tab),
                    "restore" | "undo" => self.restore_closed_tab(),
                    "rename" => {
                        if rest.is_empty() {
                            self.set_toast("Usage: /tab rename <name>");
                        } else {
                            let t = self.current_mut();
                            t.title = rest.chars().take(24).collect();
                            t.custom_title = true;
                            self.set_toast(format!("Renamed tab → \"{}\"", rest));
                        }
                    }
                    _ => self.set_toast("Usage: /tab [new|close|restore|rename <name>]"),
                }
            }
            "/close" => self.close_tab(self.active_tab),
            "/clear" => {
                let t = self.current_mut();
                t.stop_stream();
                t.messages.clear();
                t.scroll = 0;
                t.max_scroll = 0;
                t.auto_scroll = true;
                self.set_toast("Cleared view");
            }
            "/new" => {
                let t = self.current_mut();
                t.stop_stream();
                t.messages.clear();
                t.total_tokens = 0;
                t.scroll = 0;
                t.max_scroll = 0;
                t.auto_scroll = true;
                t.custom_title = false;
                t.title = "New chat".to_string();
                self.set_toast("Reset current tab");
            }
            "/model" => {
                if arg.is_empty() {
                    self.overlay = Overlay::ModelPicker;
                } else {
                    self.config.model = arg.to_string();
                    let _ = self.config.save();
                    self.set_toast(format!("Model → {}", arg));
                }
            }
            "/theme" => {
                let next = self.theme.kind.next();
                self.theme = Theme::from_kind(next);
                self.config.theme = next.name().to_string();
                let _ = self.config.save();
                self.set_toast(format!("Theme → {}", next.name()));
            }
            "/motion" => {
                self.config.reduced_motion = !self.config.reduced_motion;
                let _ = self.config.save();
                let label = if self.config.reduced_motion { "reduced" } else { "full" };
                self.set_toast(format!("Motion → {label}"));
            }
            "/key" => {
                if arg.is_empty() {
                    let status = if self.config.has_key() { "configured" } else { "not set" };
                    self.push_system(format!(
                        "API key is currently **{status}**. Use `/key YOUR_GEMINI_API_KEY` to save it securely (`0600`)."
                    ));
                } else {
                    self.config.api_key = Some(arg.to_string());
                    self.demo_mode = false;
                    match self.config.save() {
                        Ok(p) => self.push_system(format!(
                            "Saved Gemini API key to `{}` (`0600`). Switched to **live** mode.",
                            p.display()
                        )),
                        Err(e) => self.push_system(format!("Could not save config: {e}")),
                    }
                }
            }
            "/system" => {
                if arg.is_empty() {
                    self.config.system_prompt = None;
                    let _ = self.config.save();
                    self.set_toast("Cleared system instruction");
                } else {
                    self.config.system_prompt = Some(arg.to_string());
                    let _ = self.config.save();
                    self.set_toast("Updated system instruction");
                }
            }
            "/demo" => {
                self.demo_mode = !self.demo_mode;
                let label = if self.demo_mode { "demo preview" } else { "live API" };
                self.set_toast(format!("Mode → {label}"));
            }
            "/export" => {
                let path = "/tmp/gemini-tui-chat.md";
                let mut md = format!("# {}\n\n", self.current().title);
                for m in &self.current().messages {
                    match m.role {
                        Role::User => md.push_str(&format!("## You\n\n{}\n\n", m.text)),
                        Role::Assistant => md.push_str(&format!(
                            "## Gemini ({})\n\n{}\n\n",
                            m.model.as_deref().unwrap_or(&self.config.model),
                            m.text
                        )),
                        Role::System => md.push_str(&format!("> {}\n\n", m.text)),
                    }
                }
                match std::fs::write(path, md) {
                    Ok(_) => self.set_toast(format!("Exported to {path}")),
                    Err(e) => self.set_toast(format!("Export failed: {e}")),
                }
            }
            "/help" => {
                let mut out = String::from("### Commands & Shortcuts\n\n");
                for c in SLASH_COMMANDS {
                    if c.arg_hint.is_empty() {
                        out.push_str(&format!("- `{}` — {}\n", c.name, c.desc));
                    } else {
                        out.push_str(&format!("- `{} {}` — {}\n", c.name, c.arg_hint, c.desc));
                    }
                }
                out.push_str("\n**Tabs:** `Ctrl+T` new · `Ctrl+X` close · `Ctrl+Z` restore · `Ctrl+Tab` / `Alt+1..9` switch · click tab / `+` / `×`\n");
                out.push_str("**Editing:** `Enter` send · `Alt/Shift+Enter` newline · `Ctrl+W` del word · `Esc` stop stream · `Ctrl+G` latest · `Ctrl+C` quit");
                self.push_system(out);
            }
            _ => {
                self.set_toast(format!("Unknown command: {cmd} (try /help)"));
            }
        }
    }

    fn push_system(&mut self, text: String) {
        let t = self.current_mut();
        t.messages.push(Message {
            role: Role::System,
            text,
            model: None,
            elapsed_secs: None,
            is_error: false,
        });
        t.auto_scroll = true;
    }
}

fn prev_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.saturating_sub(1);
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn next_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = (idx + 1).min(s.len());
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}
