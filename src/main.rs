mod api;
mod app;
mod config;
mod git;
mod markdown;
mod theme;
mod ui;

use app::{App, Overlay, Tab};
use config::{Config, AVAILABLE_MODELS};
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::{CrosstermBackend, TestBackend};
use ratatui::layout::Rect;
use ratatui::Terminal;
use std::io;
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().collect();

    if args
        .iter()
        .any(|a| matches!(a.as_str(), "--bench" | "--preview" | "--preview-hero" | "--preview-narrow"))
    {
        return run_headless_preview(&args);
    }

    let orig_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = restore_terminal();
        orig_hook(info);
    }));

    let config = Config::load();
    let (stream_tx, stream_rx) = mpsc::channel();
    let (git_tx, git_rx) = mpsc::channel();
    let mut app = App::new(config, stream_tx);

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

fn run_headless_preview(args: &[String]) -> io::Result<()> {
    let hero = args.iter().any(|a| a == "--preview-hero");
    let narrow = args.iter().any(|a| a == "--preview-narrow");
    let bench_only = args.iter().any(|a| a == "--bench") && !hero && !narrow && !args.iter().any(|a| a == "--preview");

    let start = Instant::now();
    let cfg = Config::load();
    let (tx, _rx) = mpsc::channel();
    let mut app = App::new(cfg, tx);
    app.cwd_label = "~/gemini-tui".to_string();
    app.git_branch = Some("main".to_string());

    if !hero && !bench_only {
        app.tabs[0].derive_title_from("Rust startup speed");
        app.tabs[0].total_tokens = 142;
        app.tabs[0].messages.push(app::Message {
            role: app::Role::User,
            text: "Show me the redesigned Gemini terminal layout with tabs.".into(),
            model: None,
            elapsed_secs: None,
            is_error: false,
        });
        app.tabs[0].messages.push(app::Message {
            role: app::Role::Assistant,
            text: "## Redesigned with design-principles\n\nAll text tokens pass **WCAG AA contrast** (`>= 4.5:1`) with native multi-tab sessions.\n\n- `Ctrl+T` new tab · `Ctrl+X` close tab (`Ctrl+Z` restores)\n- `Ctrl+Tab` / `Alt+1..9` switch · click tab, `+`, or `×`\n- Reduced motion via `REDUCED_MOTION=1` or `/motion`\n\n```rust\nfn main() {\n    println!(\"Ready in milliseconds ✦\");\n}\n```".into(),
            model: Some(app.config.model.clone()),
            elapsed_secs: Some(0.4),
            is_error: false,
        });
        let mut t2 = Tab::new(2, "API design");
        t2.unread = true;
        app.tabs.push(t2);
        let mut t3 = Tab::new(3, "Refactor");
        t3.is_streaming = true;
        app.tabs.push(t3);
    }

    let (w, h) = if narrow { (56, 20) } else { (100, 30) };
    let backend = TestBackend::new(w, h);
    let mut terminal = Terminal::new(backend)?;
    terminal.draw(|f| ui::render(f, &mut app))?;
    let elapsed = start.elapsed();

    if !bench_only {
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
    Ok(())
}

fn restore_terminal() -> io::Result<()> {
    disable_raw_mode()?;
    execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture)?;
    Ok(())
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
    stream_rx: mpsc::Receiver<api::TabStreamEvent>,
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

        let poll_timeout = if app.config.reduced_motion {
            if app.any_streaming() {
                Duration::from_millis(120)
            } else {
                Duration::from_millis(250)
            }
        } else if app.any_streaming() {
            Duration::from_millis(50)
        } else {
            Duration::from_millis(120)
        };

        if event::poll(poll_timeout)? {
            match event::read()? {
                Event::Key(key) if key.kind != KeyEventKind::Release => handle_key(app, key),
                Event::Mouse(mouse) => handle_mouse(app, mouse),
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

fn point_in(rect: Rect, col: u16, row: u16) -> bool {
    col >= rect.x && col < rect.x + rect.width && row >= rect.y && row < rect.y + rect.height
}

fn handle_mouse(app: &mut App, mouse: MouseEvent) {
    match mouse.kind {
        MouseEventKind::ScrollUp => app.scroll_up(3),
        MouseEventKind::ScrollDown => app.scroll_down(3),
        MouseEventKind::Down(MouseButton::Left) => {
            if app.overlay != Overlay::None {
                return;
            }
            let (col, row) = (mouse.column, mouse.row);

            if let Some(add_rect) = app.new_tab_hit {
                if point_in(add_rect, col, row) {
                    app.new_tab();
                    return;
                }
            }
            for hit in app.tab_hits.clone() {
                if point_in(hit.close_area, col, row) {
                    app.close_tab(hit.index);
                    return;
                }
                if point_in(hit.area, col, row) {
                    app.select_tab(hit.index);
                    return;
                }
            }
            if let Some(jump) = app.jump_pill_hit {
                if point_in(jump, col, row) {
                    app.jump_to_bottom();
                    return;
                }
            }
            for chip in app.hero_chip_hits.clone() {
                if point_in(chip.area, col, row) {
                    app.activate_chip(chip.kind);
                    return;
                }
            }
        }
        _ => {}
    }
}

fn handle_key(app: &mut App, key: KeyEvent) {
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        if app.current().is_streaming {
            app.stop_current_stream();
        } else {
            app.stop_all_streams();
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

    // Tab switching & lifecycle shortcuts (keyboard-first).
    match (key.code, key.modifiers) {
        (KeyCode::Char('t'), m) if m.contains(KeyModifiers::CONTROL) => {
            app.new_tab();
            return;
        }
        (KeyCode::Char('x'), m) if m.contains(KeyModifiers::CONTROL) => {
            app.close_tab(app.active_tab);
            return;
        }
        (KeyCode::Char('z'), m) if m.contains(KeyModifiers::CONTROL) => {
            app.restore_closed_tab();
            return;
        }
        (KeyCode::Tab, m) if m.contains(KeyModifiers::CONTROL) => {
            app.next_tab();
            return;
        }
        (KeyCode::BackTab, m) if m.contains(KeyModifiers::CONTROL) => {
            app.prev_tab();
            return;
        }
        (KeyCode::Right, m) if m.contains(KeyModifiers::ALT) => {
            app.next_tab();
            return;
        }
        (KeyCode::Left, m) if m.contains(KeyModifiers::ALT) => {
            app.prev_tab();
            return;
        }
        (KeyCode::Char(d), m) if m.contains(KeyModifiers::ALT) && ('1'..='9').contains(&d) => {
            let idx = (d as u8 - b'1') as usize;
            app.select_tab(idx);
            return;
        }
        _ => {}
    }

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
                    let t = app.current_mut();
                    t.input = if cmd.arg_hint.is_empty() {
                        cmd.name.to_string()
                    } else {
                        format!("{} ", cmd.name)
                    };
                    t.cursor = t.input.len();
                    app.slash_idx = 0;
                }
                return;
            }
            _ => {}
        }
    }

    match (key.code, key.modifiers) {
        (KeyCode::Esc, _) => {
            if app.current().is_streaming {
                app.stop_current_stream();
            } else if !app.current().input.is_empty() {
                let t = app.current_mut();
                t.input.clear();
                t.cursor = 0;
            }
        }
        (KeyCode::Char('k'), m) if m.contains(KeyModifiers::CONTROL) => {
            app.overlay = Overlay::ModelPicker;
        }
        (KeyCode::Char('l'), m) if m.contains(KeyModifiers::CONTROL) => {
            let t = app.current_mut();
            t.stop_stream();
            t.messages.clear();
            t.scroll = 0;
            t.max_scroll = 0;
            t.auto_scroll = true;
            app.set_toast("Cleared view");
        }
        (KeyCode::Char('g'), m) if m.contains(KeyModifiers::CONTROL) => app.jump_to_bottom(),
        (KeyCode::Char('w'), m) if m.contains(KeyModifiers::CONTROL) => app.delete_word_back(),
        (KeyCode::Char('u'), m) if m.contains(KeyModifiers::CONTROL) => {
            app.clear_line_before_cursor()
        }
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
        (KeyCode::Char(ch), m)
            if !m.contains(KeyModifiers::CONTROL) && !m.contains(KeyModifiers::ALT) =>
        {
            app.insert_char(ch);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app() -> App {
        let (tx, _rx) = mpsc::channel();
        App::new(Config::default(), tx)
    }

    #[test]
    fn tab_add_switch_close_and_restore() {
        let mut app = test_app();
        assert_eq!(app.tabs.len(), 1);
        app.tabs[0].messages.push(app::Message {
            role: app::Role::User,
            text: "First tab".into(),
            model: None,
            elapsed_secs: None,
            is_error: false,
        });
        app.tabs[0].derive_title_from("First tab question");
        app.new_tab();
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.active_tab, 1);

        app.select_tab(0);
        assert_eq!(app.active_tab, 0);
        app.close_tab(0);
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.closed_tabs.len(), 1);

        app.restore_closed_tab();
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.tabs[app.active_tab].title, "First tab question");
    }

    #[test]
    fn closing_last_tab_resets_cleanly() {
        let mut app = test_app();
        app.close_tab(0);
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.active_tab, 0);
        assert_eq!(app.tabs[0].title, "New chat");
    }

    #[test]
    fn background_stream_marks_unread_only_when_inactive() {
        let mut app = test_app();
        let tab1_id = app.tabs[0].id;
        app.new_tab();
        assert_eq!(app.active_tab, 1);
        app.on_stream_event(api::TabStreamEvent {
            tab_id: tab1_id,
            event: api::StreamEvent::Done,
        });
        assert!(app.tabs[0].unread);
        app.select_tab(0);
        assert!(!app.tabs[0].unread);
    }

    #[test]
    fn code_block_preserves_indentation() {
        let theme = theme::Theme::from_kind(theme::ThemeKind::GeminiDark);
        let lines = markdown::render_markdown("```rust\nfn main() {\n    hi();\n}\n```", 60, &theme);
        let joined: Vec<String> = lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>())
            .collect();
        assert!(joined.iter().any(|l| l.contains("│     hi();")), "got: {joined:?}");
    }
}
