mod api;
mod app;
mod config;
mod git;
mod markdown;
mod theme;
mod ui;

use app::{App, Overlay};
use config::{Config, AVAILABLE_MODELS};
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::{CrosstermBackend, TestBackend};
use ratatui::Terminal;
use std::io;
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().collect();

    // Fast headless render check & startup timing: `gemini-tui --bench` or `--preview`
    if args.iter().any(|a| a == "--bench" || a == "--preview") {
        let start = Instant::now();
        let cfg = Config::load();
        let (tx, _rx) = mpsc::channel();
        let mut app = App::new(cfg, tx);
        if args.iter().any(|a| a == "--preview") {
            app.messages.push(app::Message {
                role: app::Role::User,
                text: "Show me how fast this Gemini terminal UI boots and renders markdown.".into(),
                model: None,
                elapsed_secs: None,
                is_error: false,
            });
            app.messages.push(app::Message {
                role: app::Role::Assistant,
                text: "## Built for instant launch\n\nStarts directly in Rust with **zero async runtime overhead**.\n\n- Crisp Gemini gradient header & sparkle spinner\n- Clean opencode-style centered stream & composer\n- Direct SSE streaming with `/model`, `/theme`, and `/key`\n\n```rust\nfn main() {\n    println!(\"Ready in milliseconds ✦\");\n}\n```".into(),
                model: Some(app.config.model.clone()),
                elapsed_secs: Some(0.4),
                is_error: false,
            });
        }
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend)?;
        terminal.draw(|f| ui::render(f, &mut app))?;
        let elapsed = start.elapsed();

        if args.iter().any(|a| a == "--preview") {
            let buf = terminal.backend().buffer();
            for y in 0..buf.area.height {
                let mut line = String::new();
                for x in 0..buf.area.width {
                    line.push_str(buf[(x, y)].symbol());
                }
                println!("{}", line.trim_end());
            }
        }
        println!("first_frame_ms={:.2}", elapsed.as_secs_f64() * 1000.0);
        return Ok(());
    }

    // Install panic hook so the terminal is always restored cleanly.
    let orig_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = restore_terminal();
        orig_hook(info);
    }));

    // Load config + spawn terminal immediately for instant first frame.
    let config = Config::load();
    let (stream_tx, stream_rx) = mpsc::channel();
    let (git_tx, git_rx) = mpsc::channel();
    let mut app = App::new(config, stream_tx);

    // Detect git branch & cwd off the main thread so startup never waits on git.
    std::thread::spawn(move || {
        let _ = git_tx.send(git::detect_git_info());
    });

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let res = run_loop(&mut terminal, &mut app, stream_rx, git_rx);

    let _ = restore_terminal();
    terminal.show_cursor()?;
    res
}

fn restore_terminal() -> io::Result<()> {
    disable_raw_mode()?;
    execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture)?;
    Ok(())
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
    stream_rx: mpsc::Receiver<api::StreamEvent>,
    git_rx: mpsc::Receiver<git::GitInfo>,
) -> io::Result<()> {
    loop {
        while let Ok(info) = git_rx.try_recv() {
            app.apply_git_info(info);
        }
        while let Ok(ev) = stream_rx.try_recv() {
            app.on_stream_event(ev);
        }

        terminal.draw(|f| ui::render(f, app))?;

        if app.should_quit {
            break;
        }

        let poll_timeout = if app.is_streaming {
            Duration::from_millis(50)
        } else {
            Duration::from_millis(120)
        };

        if event::poll(poll_timeout)? {
            match event::read()? {
                Event::Key(key) if key.kind != KeyEventKind::Release => handle_key(app, key),
                Event::Mouse(mouse) => match mouse.kind {
                    MouseEventKind::ScrollUp => app.scroll_up(3),
                    MouseEventKind::ScrollDown => app.scroll_down(3),
                    _ => {}
                },
                Event::Paste(text) => {
                    for ch in text.chars() {
                        if ch != '\r' {
                            app.insert_char(ch);
                        }
                    }
                }
                _ => {}
            }
        }

        app.tick = app.tick.wrapping_add(1);
    }
    Ok(())
}

fn handle_key(app: &mut App, key: KeyEvent) {
    // Global quit / interrupt.
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        if app.is_streaming {
            app.stop_stream();
        } else {
            app.should_quit = true;
        }
        return;
    }

    if app.overlay == Overlay::ModelPicker {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => app.overlay = Overlay::None,
            KeyCode::Up | KeyCode::Char('k') => {
                app.model_idx = app.model_idx.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if app.model_idx + 1 < AVAILABLE_MODELS.len() {
                    app.model_idx += 1;
                }
            }
            KeyCode::Enter => app.select_model(app.model_idx),
            _ => {}
        }
        return;
    }

    // Slash palette navigation takes priority when open.
    let slash_len = app.slash_matches().len();
    if slash_len > 0 {
        match key.code {
            KeyCode::Up => {
                app.slash_idx = app.slash_idx.saturating_sub(1);
                return;
            }
            KeyCode::Down => {
                app.slash_idx = (app.slash_idx + 1).min(slash_len - 1);
                return;
            }
            KeyCode::Tab => {
                let matches = app.slash_matches();
                if let Some(cmd) = matches.get(app.slash_idx.min(matches.len() - 1)) {
                    app.input = if cmd.arg_hint.is_empty() {
                        cmd.name.to_string()
                    } else {
                        format!("{} ", cmd.name)
                    };
                    app.cursor = app.input.len();
                    app.slash_idx = 0;
                }
                return;
            }
            _ => {}
        }
    }

    match (key.code, key.modifiers) {
        (KeyCode::Esc, _) => {
            if app.is_streaming {
                app.stop_stream();
            } else if !app.input.is_empty() {
                app.input.clear();
                app.cursor = 0;
            }
        }
        (KeyCode::Char('k'), m) if m.contains(KeyModifiers::CONTROL) => {
            app.overlay = Overlay::ModelPicker;
        }
        (KeyCode::Char('l'), m) if m.contains(KeyModifiers::CONTROL) => {
            app.stop_stream();
            app.messages.clear();
            app.scroll = 0;
            app.max_scroll = 0;
            app.auto_scroll = true;
            app.set_toast("Cleared view");
        }
        (KeyCode::Char('g'), m) if m.contains(KeyModifiers::CONTROL) => app.jump_to_bottom(),
        (KeyCode::Char('w'), m) if m.contains(KeyModifiers::CONTROL) => app.delete_word_back(),
        (KeyCode::Char('u'), m) if m.contains(KeyModifiers::CONTROL) => app.clear_line_before_cursor(),
        (KeyCode::Char('a'), m) if m.contains(KeyModifiers::CONTROL) => app.move_home(),
        (KeyCode::Char('e'), m) if m.contains(KeyModifiers::CONTROL) => app.move_end(),
        (KeyCode::Enter, m) if m.contains(KeyModifiers::ALT) || m.contains(KeyModifiers::SHIFT) => {
            app.insert_char('\n');
        }
        (KeyCode::Enter, _) => app.submit(),
        (KeyCode::Backspace, _) => app.delete_back(),
        (KeyCode::Left, _) => app.move_left(),
        (KeyCode::Right, _) => app.move_right(),
        (KeyCode::Home, _) => app.move_home(),
        (KeyCode::End, _) => app.move_end(),
        (KeyCode::PageUp, _) => app.scroll_up(8),
        (KeyCode::PageDown, _) => app.scroll_down(8),
        (KeyCode::Up, _) => app.scroll_up(2),
        (KeyCode::Down, _) => app.scroll_down(2),
        (KeyCode::Char(ch), m) if !m.contains(KeyModifiers::CONTROL) && !m.contains(KeyModifiers::ALT) => {
            app.insert_char(ch);
        }
        _ => {}
    }
}
