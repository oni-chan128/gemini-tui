use crate::api::{spawn_demo_stream, spawn_gemini_stream, ApiMessage, StreamEvent};
use crate::config::{Config, AVAILABLE_MODELS};
use crate::git::GitInfo;
use crate::theme::{Theme, ThemeKind};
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
    SlashCommand { name: "/model", arg_hint: "", desc: "Switch Gemini model" },
    SlashCommand { name: "/theme", arg_hint: "", desc: "Cycle color theme" },
    SlashCommand { name: "/key", arg_hint: "<api_key>", desc: "Save Gemini API key (0600)" },
    SlashCommand { name: "/system", arg_hint: "<prompt>", desc: "Set or clear system instruction" },
    SlashCommand { name: "/new", arg_hint: "", desc: "Start a fresh session" },
    SlashCommand { name: "/clear", arg_hint: "", desc: "Clear visible messages" },
    SlashCommand { name: "/demo", arg_hint: "", desc: "Toggle demo preview mode" },
    SlashCommand { name: "/export", arg_hint: "", desc: "Save chat to /tmp/gemini-tui-chat.md" },
    SlashCommand { name: "/help", arg_hint: "", desc: "Show commands & keybindings" },
    SlashCommand { name: "/quit", arg_hint: "", desc: "Exit gemini-tui" },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    None,
    ModelPicker,
}

pub struct App {
    pub config: Config,
    pub theme: Theme,
    pub messages: Vec<Message>,
    pub input: String,
    pub cursor: usize, // byte index inside `input`
    pub scroll: u16,
    pub max_scroll: u16,
    pub auto_scroll: bool,
    pub is_streaming: bool,
    pub stream_started: Option<Instant>,
    pub cancel_flag: Option<Arc<AtomicBool>>,
    pub total_tokens: u64,
    pub demo_mode: bool,
    pub git_branch: Option<String>,
    pub cwd_label: String,
    pub overlay: Overlay,
    pub model_idx: usize,
    pub slash_idx: usize,
    pub toast: Option<(String, Instant)>,
    pub tick: u64,
    pub should_quit: bool,
    pub stream_tx: Sender<StreamEvent>,
}

impl App {
    pub fn new(config: Config, stream_tx: Sender<StreamEvent>) -> Self {
        let theme = Theme::from_kind(ThemeKind::from_name(&config.theme));
        let demo_mode = !config.has_key();
        let model_idx = AVAILABLE_MODELS
            .iter()
            .position(|(id, _)| *id == config.model)
            .unwrap_or(0);

        Self {
            config,
            theme,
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
        }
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
        if at.elapsed().as_secs_f32() < 3.5 {
            Some(msg.as_str())
        } else {
            None
        }
    }

    pub fn slash_matches(&self) -> Vec<&'static SlashCommand> {
        if !self.input.starts_with('/') || self.input.contains('\n') {
            return Vec::new();
        }
        let first_word = self.input.split_whitespace().next().unwrap_or("");
        if self.input.contains(' ') {
            return Vec::new();
        }
        SLASH_COMMANDS
            .iter()
            .filter(|c| c.name.starts_with(first_word))
            .collect()
    }

    pub fn input_is_secret(&self) -> bool {
        self.input.starts_with("/key ")
    }

    pub fn masked_input(&self) -> String {
        if let Some(rest) = self.input.strip_prefix("/key ") {
            format!("/key {}", "•".repeat(rest.chars().count()))
        } else {
            self.input.clone()
        }
    }

    pub fn insert_char(&mut self, ch: char) {
        self.input.insert(self.cursor, ch);
        self.cursor += ch.len_utf8();
        self.slash_idx = 0;
    }

    pub fn delete_back(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let prev = prev_char_boundary(&self.input, self.cursor);
        self.input.drain(prev..self.cursor);
        self.cursor = prev;
        self.slash_idx = 0;
    }

    pub fn delete_word_back(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let mut pos = self.cursor;
        while pos > 0 {
            let prev = prev_char_boundary(&self.input, pos);
            if !self.input[prev..pos].chars().all(|c| c.is_whitespace()) {
                break;
            }
            pos = prev;
        }
        while pos > 0 {
            let prev = prev_char_boundary(&self.input, pos);
            if self.input[prev..pos].chars().all(|c| c.is_whitespace()) {
                break;
            }
            pos = prev;
        }
        self.input.drain(pos..self.cursor);
        self.cursor = pos;
        self.slash_idx = 0;
    }

    pub fn move_left(&mut self) {
        if self.cursor > 0 {
            self.cursor = prev_char_boundary(&self.input, self.cursor);
        }
    }

    pub fn move_right(&mut self) {
        if self.cursor < self.input.len() {
            self.cursor = next_char_boundary(&self.input, self.cursor);
        }
    }

    pub fn move_home(&mut self) {
        let start = self.input[..self.cursor].rfind('\n').map(|i| i + 1).unwrap_or(0);
        self.cursor = start;
    }

    pub fn move_end(&mut self) {
        let end = self.input[self.cursor..]
            .find('\n')
            .map(|i| self.cursor + i)
            .unwrap_or(self.input.len());
        self.cursor = end;
    }

    pub fn clear_line_before_cursor(&mut self) {
        let start = self.input[..self.cursor].rfind('\n').map(|i| i + 1).unwrap_or(0);
        self.input.drain(start..self.cursor);
        self.cursor = start;
    }

    pub fn scroll_up(&mut self, amount: u16) {
        self.scroll = self.scroll.saturating_sub(amount);
        self.auto_scroll = self.scroll >= self.max_scroll;
    }

    pub fn scroll_down(&mut self, amount: u16) {
        self.scroll = self.scroll.saturating_add(amount).min(self.max_scroll);
        self.auto_scroll = self.scroll >= self.max_scroll;
    }

    pub fn jump_to_bottom(&mut self) {
        self.scroll = self.max_scroll;
        self.auto_scroll = true;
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
            self.set_toast("Stopped generation");
        }
    }

    pub fn on_stream_event(&mut self, ev: StreamEvent) {
        match ev {
            StreamEvent::Delta(chunk) => {
                if let Some(last) = self.messages.last_mut() {
                    if last.role == Role::Assistant && !last.is_error {
                        last.text.push_str(&chunk);
                    }
                }
                if self.auto_scroll {
                    self.scroll = self.max_scroll;
                }
            }
            StreamEvent::Tokens(tok) => {
                self.total_tokens = tok;
            }
            StreamEvent::Error(err) => {
                self.is_streaming = false;
                self.cancel_flag = None;
                let elapsed = self.stream_started.take().map(|s| s.elapsed().as_secs_f32());
                if let Some(last) = self.messages.last_mut() {
                    if last.role == Role::Assistant && last.text.is_empty() {
                        last.text = err;
                        last.is_error = true;
                        last.elapsed_secs = elapsed;
                        return;
                    }
                }
                self.messages.push(Message {
                    role: Role::Assistant,
                    text: err,
                    model: Some(self.config.model.clone()),
                    elapsed_secs: elapsed,
                    is_error: true,
                });
            }
            StreamEvent::Done => {
                self.is_streaming = false;
                self.cancel_flag = None;
                let elapsed = self.stream_started.take().map(|s| s.elapsed().as_secs_f32());
                if let Some(last) = self.messages.last_mut() {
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
            if !cmd.arg_hint.is_empty() && self.input.trim() == cmd.name {
                self.input = format!("{} ", cmd.name);
                self.cursor = self.input.len();
                self.slash_idx = 0;
                return;
            }
            if self.input.trim() != cmd.name {
                self.input = cmd.name.to_string();
                self.cursor = self.input.len();
            }
        }

        let text = self.input.trim().to_string();
        if text.is_empty() {
            return;
        }
        self.input.clear();
        self.cursor = 0;
        self.slash_idx = 0;

        if text.starts_with('/') {
            self.run_command(&text);
            return;
        }

        if self.is_streaming {
            self.set_toast("Wait for the current reply or press Esc");
            return;
        }

        self.messages.push(Message {
            role: Role::User,
            text: text.clone(),
            model: None,
            elapsed_secs: None,
            is_error: false,
        });
        self.messages.push(Message {
            role: Role::Assistant,
            text: String::new(),
            model: Some(self.config.model.clone()),
            elapsed_secs: None,
            is_error: false,
        });
        self.auto_scroll = true;
        self.is_streaming = true;
        self.stream_started = Some(Instant::now());

        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(cancel.clone());

        if self.demo_mode || !self.config.has_key() {
            spawn_demo_stream(text, self.config.model.clone(), self.stream_tx.clone(), cancel);
            return;
        }

        let history: Vec<ApiMessage> = self
            .messages
            .iter()
            .filter(|m| !m.is_error && !m.text.is_empty())
            .filter_map(|m| match m.role {
                Role::User => Some(ApiMessage { role: "user", text: m.text.clone() }),
                Role::Assistant => Some(ApiMessage { role: "model", text: m.text.clone() }),
                Role::System => None,
            })
            .collect();

        spawn_gemini_stream(
            self.config.api_key.clone().unwrap_or_default(),
            self.config.model.clone(),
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

    fn run_command(&mut self, raw: &str) {
        let mut parts = raw.splitn(2, ' ');
        let cmd = parts.next().unwrap_or("");
        let arg = parts.next().map(str::trim).unwrap_or("");

        match cmd {
            "/quit" | "/exit" | "/q" => {
                self.stop_stream();
                self.should_quit = true;
            }
            "/clear" => {
                self.stop_stream();
                self.messages.clear();
                self.scroll = 0;
                self.max_scroll = 0;
                self.auto_scroll = true;
                self.set_toast("Cleared view");
            }
            "/new" => {
                self.stop_stream();
                self.messages.clear();
                self.total_tokens = 0;
                self.scroll = 0;
                self.max_scroll = 0;
                self.auto_scroll = true;
                self.set_toast("Started new session");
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
            "/key" => {
                if arg.is_empty() {
                    let status = if self.config.has_key() { "configured" } else { "not set" };
                    self.push_system(format!("API key is currently **{status}**. Use `/key YOUR_GEMINI_API_KEY` to save it securely (`0600`)."));
                } else {
                    self.config.api_key = Some(arg.to_string());
                    self.demo_mode = false;
                    match self.config.save() {
                        Ok(p) => self.push_system(format!("Saved Gemini API key to `{}` (`0600`). Switched to **live** mode.", p.display())),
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
                let mut md = String::new();
                for m in &self.messages {
                    match m.role {
                        Role::User => md.push_str(&format!("## You\n\n{}\n\n", m.text)),
                        Role::Assistant => md.push_str(&format!("## Gemini ({})\n\n{}\n\n", m.model.as_deref().unwrap_or(&self.config.model), m.text)),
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
                out.push_str("\n**Keys:** `Enter` send · `Alt/Shift+Enter` newline · `↑↓` / mouse scroll · `Esc` stop stream · `Ctrl+K` models · `Ctrl+L` clear · `Ctrl+C` quit");
                self.push_system(out);
            }
            _ => {
                self.set_toast(format!("Unknown command: {cmd} (try /help)"));
            }
        }
    }

    fn push_system(&mut self, text: String) {
        self.messages.push(Message {
            role: Role::System,
            text,
            model: None,
            elapsed_secs: None,
            is_error: false,
        });
        self.auto_scroll = true;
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
