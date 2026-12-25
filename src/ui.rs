use crate::app::{App, Overlay, Role};
use crate::config::AVAILABLE_MODELS;
use crate::markdown::{render_markdown, wrap_spans};
use crate::theme::Theme;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use ratatui::Frame;

const MAX_CONTENT_WIDTH: u16 = 96;
const SPINNER_FRAMES: &[&str] = &["✦", "✧", "⋆", "✶", "✦", "✺"];

pub fn render(f: &mut Frame, app: &mut App) {
    let area = f.area();
    let theme = app.theme;

    // Fill entire canvas with theme background.
    f.render_widget(Block::default().style(Style::default().bg(theme.bg)), area);

    let col = centered_column(area, MAX_CONTENT_WIDTH);
    let composer_h = composer_height(app, col.width);

    let has_messages = !app.messages.is_empty();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(if has_messages {
            vec![
                Constraint::Length(1),          // Minimal top bar
                Constraint::Min(4),             // Chat stream
                Constraint::Length(composer_h), // Rounded composer
                Constraint::Length(1),          // Compact status bar
            ]
        } else {
            vec![
                Constraint::Length(1),          // Top bar
                Constraint::Min(8),             // Gemini hero
                Constraint::Length(composer_h), // Rounded composer
                Constraint::Length(1),          // Compact status bar
            ]
        })
        .split(col);

    render_top_bar(f, app, chunks[0], &theme);

    if has_messages {
        render_chat(f, app, chunks[1], &theme);
    } else {
        render_hero(f, app, chunks[1], &theme);
    }

    render_composer(f, app, chunks[2], &theme);
    render_status_bar(f, app, chunks[3], &theme);

    // Floating slash-command palette directly above the composer.
    let matches = app.slash_matches();
    if !matches.is_empty() && app.overlay == Overlay::None {
        render_slash_palette(f, app, chunks[2], &matches, &theme);
    }

    // Floating jump-to-latest pill when scrolled up.
    if has_messages && !app.auto_scroll && app.max_scroll > 0 {
        render_jump_pill(f, chunks[1], &theme);
    }

    // Interactive model picker modal.
    if app.overlay == Overlay::ModelPicker {
        render_model_picker(f, app, area, &theme);
    }
}

fn centered_column(area: Rect, max_w: u16) -> Rect {
    let pad = if area.width > max_w + 4 {
        (area.width - max_w) / 2
    } else if area.width > 4 {
        2
    } else {
        0
    };
    let width = area.width.saturating_sub(pad * 2).max(1);
    Rect::new(area.x + pad, area.y, width, area.height)
}

fn composer_height(app: &App, col_w: u16) -> u16 {
    let inner_w = col_w.saturating_sub(4).max(10) as usize;
    let display = app.masked_input();
    let lines: usize = if display.is_empty() {
        1
    } else {
        display
            .split('\n')
            .map(|l| (l.chars().count().max(1) + inner_w - 1) / inner_w)
            .sum()
    };
    (lines.clamp(1, 5) as u16) + 2
}

fn render_top_bar(f: &mut Frame, app: &App, area: Rect, theme: &Theme) {
    let phase = (app.tick as f32 * 0.02) % 1.0;
    let mut left: Vec<Span<'static>> = Vec::new();
    left.extend(theme.gradient_spans("✦ gemini", phase, true));
    left.push(Span::styled("  ·  ".to_string(), Style::default().fg(theme.fg_dim)));
    left.push(Span::styled(
        truncate_left(&app.cwd_label, 34),
        Style::default().fg(theme.fg_muted),
    ));

    let mut right_parts: Vec<Span<'static>> = Vec::new();
    if let Some(ref br) = app.git_branch {
        right_parts.push(Span::styled(
            format!("⎇ {}  ", truncate_right(br, 18)),
            Style::default().fg(theme.accent_secondary),
        ));
    }
    right_parts.push(Span::styled(
        theme.kind.name().to_string(),
        Style::default().fg(theme.fg_dim),
    ));

    let right_w: usize = right_parts.iter().map(|s| s.content.chars().count()).sum();
    let left_w: usize = left.iter().map(|s| s.content.chars().count()).sum();
    let gap = (area.width as usize).saturating_sub(left_w + right_w);

    let mut spans = left;
    spans.push(Span::raw(" ".repeat(gap)));
    spans.extend(right_parts);

    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_hero(f: &mut Frame, app: &App, area: Rect, theme: &Theme) {
    let phase = (app.tick as f32 * 0.015) % 1.0;
    let mut lines: Vec<Line<'static>> = Vec::new();

    let hero_h = 10u16;
    let top_pad = area.height.saturating_sub(hero_h) / 2;
    for _ in 0..top_pad {
        lines.push(Line::default());
    }

    // Sleek Gemini 4-point sparkle mark.
    lines.push(Line::from(theme.gradient_spans("      ╱╲      ", phase, true)));
    lines.push(Line::from(theme.gradient_spans("   ───✦───   ", phase + 0.15, true)));
    lines.push(Line::from(theme.gradient_spans("      ╲╱      ", phase + 0.3, true)));
    lines.push(Line::default());

    let wordmark = theme.gradient_spans("gemini", phase + 0.1, true);
    let mut title = vec![Span::styled("✦ ", Style::default().fg(theme.gradient_color(0.2)))];
    title.extend(wordmark);
    title.push(Span::styled("  for terminal", Style::default().fg(theme.fg_muted)));
    lines.push(Line::from(title));

    let sub = if app.demo_mode {
        format!("Fast native TUI  ·  {}  ·  demo preview", app.config.model)
    } else {
        format!("Fast native TUI  ·  {}  ·  live stream", app.config.model)
    };
    lines.push(Line::from(Span::styled(sub, Style::default().fg(theme.fg_dim))));
    lines.push(Line::default());

    let p = Paragraph::new(lines).alignment(Alignment::Center);
    f.render_widget(p, area);

    // Subtle quick-hint strip near bottom of hero when terminal is tall enough.
    if area.height >= 12 && area.width >= 54 {
        let strip_y = area.y + top_pad + 8;
        if strip_y + 2 < area.y + area.height {
            let strip_w = area.width.min(78);
            let strip_x = area.x + (area.width - strip_w) / 2;
            let strip = Rect::new(strip_x, strip_y, strip_w, 3);
            let cols = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Percentage(33),
                    Constraint::Percentage(34),
                    Constraint::Percentage(33),
                ])
                .split(strip);

            let cards = [
                ("/model", "Switch Gemini model"),
                ("/theme", "Cycle color theme"),
                ("/key", "Connect live API key"),
            ];
            for (rect, (k, v)) in cols.iter().zip(cards.iter()) {
                let inner = Rect::new(rect.x + 1, rect.y, rect.width.saturating_sub(2), rect.height);
                let block = Block::default()
                    .style(Style::default().bg(theme.surface))
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(theme.border));
                let card = Paragraph::new(vec![Line::from(vec![
                    Span::styled(
                        format!("{k} "),
                        Style::default().fg(theme.accent_primary).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(*v, Style::default().fg(theme.fg_muted)),
                ])])
                .alignment(Alignment::Center)
                .block(block);
                f.render_widget(card, inner);
            }
        }
    }
}

fn render_chat(f: &mut Frame, app: &mut App, area: Rect, theme: &Theme) {
    let inner_w = area.width.saturating_sub(4).max(20) as usize;
    let mut lines: Vec<Line<'static>> = Vec::new();
    let msg_count = app.messages.len();

    for (idx, msg) in app.messages.iter().enumerate() {
        let is_last = idx + 1 == msg_count;
        match msg.role {
            Role::User => {
                let content_w = inner_w.saturating_sub(4).max(16);
                let raw_lines: Vec<Line<'static>> = msg
                    .text
                    .lines()
                    .flat_map(|l| {
                        wrap_spans(
                            vec![Span::styled(l.to_string(), Style::default().fg(theme.fg))],
                            content_w,
                        )
                    })
                    .map(Line::from)
                    .collect();

                for (li, l) in raw_lines.into_iter().enumerate() {
                    let used: usize = l.spans.iter().map(|s| s.content.chars().count()).sum();
                    let pad = content_w.saturating_sub(used) + 1;
                    let mut spans = vec![
                        Span::styled("▎ ", Style::default().fg(theme.accent_primary).bg(theme.surface)),
                    ];
                    if li == 0 {
                        spans.push(Span::styled(
                            "".to_string(),
                            Style::default().bg(theme.surface),
                        ));
                    }
                    for mut s in l.spans {
                        s.style = s.style.bg(theme.surface);
                        spans.push(s);
                    }
                    spans.push(Span::styled(" ".repeat(pad), Style::default().bg(theme.surface)));
                    lines.push(Line::from(spans));
                }
                lines.push(Line::default());
            }
            Role::Assistant => {
                let streaming_this = is_last && app.is_streaming;
                let phase = (app.tick as f32 * 0.08) % 1.0;

                // Assistant header line (Gemini sparkle + model + elapsed/status).
                let mut header = if streaming_this {
                    let spin = SPINNER_FRAMES[(app.tick as usize / 2) % SPINNER_FRAMES.len()];
                    let mut s = theme.gradient_spans(&format!("{spin} "), phase, true);
                    s.extend(theme.gradient_spans("gemini", phase + 0.2, true));
                    let elapsed = app
                        .stream_started
                        .map(|t| t.elapsed().as_secs_f32())
                        .unwrap_or(0.0);
                    s.push(Span::styled(
                        format!("  ·  thinking {:.1}s", elapsed),
                        Style::default().fg(theme.fg_dim),
                    ));
                    s
                } else {
                    let mut s = vec![Span::styled(
                        "✦ ".to_string(),
                        Style::default()
                            .fg(if msg.is_error { theme.accent_err } else { theme.accent_primary })
                            .add_modifier(Modifier::BOLD),
                    )];
                    s.push(Span::styled(
                        msg.model.as_deref().unwrap_or("gemini").to_string(),
                        Style::default().fg(theme.fg_muted),
                    ));
                    if let Some(el) = msg.elapsed_secs {
                        s.push(Span::styled(
                            format!("  ·  {:.1}s", el),
                            Style::default().fg(theme.fg_dim),
                        ));
                    }
                    s
                };

                if msg.is_error {
                    header.push(Span::styled(
                        "  ·  error",
                        Style::default().fg(theme.accent_err).add_modifier(Modifier::BOLD),
                    ));
                }
                lines.push(Line::from(header));

                if msg.text.is_empty() && streaming_this {
                    lines.push(Line::from(Span::styled(
                        "  …",
                        Style::default().fg(theme.fg_dim),
                    )));
                } else if msg.is_error {
                    for wline in wrap_spans(
                        vec![Span::styled(
                            msg.text.clone(),
                            Style::default().fg(theme.accent_err),
                        )],
                        inner_w.saturating_sub(2),
                    ) {
                        let mut spans = vec![Span::raw("  ")];
                        spans.extend(wline);
                        lines.push(Line::from(spans));
                    }
                } else {
                    let md_lines = render_markdown(&msg.text, inner_w.saturating_sub(2), theme);
                    for md in md_lines {
                        let mut spans = vec![Span::raw("  ")];
                        spans.extend(md.spans);
                        lines.push(Line::from(spans));
                    }
                }
                lines.push(Line::default());
            }
            Role::System => {
                let md_lines = render_markdown(&msg.text, inner_w.saturating_sub(4), theme);
                for md in md_lines {
                    let mut spans = vec![Span::styled(
                        "│ ",
                        Style::default().fg(theme.accent_secondary),
                    )];
                    spans.extend(md.spans);
                    lines.push(Line::from(spans));
                }
                lines.push(Line::default());
            }
        }
    }

    let total_lines = lines.len() as u16;
    let visible = area.height;
    let max_scroll = total_lines.saturating_sub(visible);
    app.max_scroll = max_scroll;
    if app.auto_scroll || app.scroll > max_scroll {
        app.scroll = max_scroll;
    }

    let para = Paragraph::new(lines).scroll((app.scroll, 0));
    f.render_widget(para, area);

    // Slim scrollbar rail only when content exceeds viewport.
    if max_scroll > 0 && area.width > 4 {
        let rail_x = area.x + area.width - 1;
        let thumb_h = ((visible as f32 / total_lines as f32) * visible as f32)
            .ceil()
            .max(1.0) as u16;
        let track = visible.saturating_sub(thumb_h);
        let thumb_y = area.y
            + ((app.scroll as f32 / max_scroll as f32) * track as f32).round() as u16;
        for row in 0..visible {
            let y = area.y + row;
            let is_thumb = y >= thumb_y && y < thumb_y + thumb_h;
            let ch = if is_thumb { "┃" } else { "│" };
            let color = if is_thumb { theme.accent_primary } else { theme.border };
            f.render_widget(
                Paragraph::new(Span::styled(ch, Style::default().fg(color))),
                Rect::new(rail_x, y, 1, 1),
            );
        }
    }
}

fn render_composer(f: &mut Frame, app: &App, area: Rect, theme: &Theme) {
    let border_color = if app.input_is_secret() {
        theme.accent_warn
    } else if app.is_streaming {
        theme.accent_secondary
    } else {
        theme.border_focus
    };

    let title_span = if app.input_is_secret() {
        Span::styled(" api key (hidden) ", Style::default().fg(theme.accent_warn))
    } else if app.is_streaming {
        Span::styled(" streaming · Esc to stop ", Style::default().fg(theme.accent_secondary))
    } else {
        Span::styled(" Ask Gemini ", Style::default().fg(theme.fg_muted))
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(theme.surface))
        .title(title_span);

    let inner = block.inner(area);
    f.render_widget(block, area);

    let display = app.masked_input();
    let content = if display.is_empty() {
        Paragraph::new(Line::from(vec![
            Span::styled("❯ ", Style::default().fg(theme.accent_primary).add_modifier(Modifier::BOLD)),
            Span::styled(
                "Message Gemini, or type / for commands…",
                Style::default().fg(theme.fg_dim),
            ),
        ]))
    } else {
        let wrapped = wrap_input(&display, inner.width.saturating_sub(3) as usize);
        let lines: Vec<Line<'static>> = wrapped
            .into_iter()
            .enumerate()
            .map(|(i, l)| {
                let prefix = if i == 0 {
                    Span::styled("❯ ", Style::default().fg(theme.accent_primary).add_modifier(Modifier::BOLD))
                } else {
                    Span::raw("  ")
                };
                Line::from(vec![prefix, Span::styled(l, Style::default().fg(theme.fg))])
            })
            .collect();
        Paragraph::new(lines)
    };
    f.render_widget(content, inner);

    // Place terminal cursor accurately when no modal is open.
    if app.overlay == Overlay::None && inner.width > 2 && inner.height > 0 {
        let before = if app.input_is_secret() {
            let masked = app.masked_input();
            let char_idx = app.input[..app.cursor].chars().count();
            masked.chars().take(char_idx).collect::<String>()
        } else {
            app.input[..app.cursor].to_string()
        };
        let wrap_w = inner.width.saturating_sub(3).max(1) as usize;
        let parts: Vec<&str> = before.split('\n').collect();
        let mut row = 0usize;
        let mut col_off = 0usize;
        for (i, part) in parts.iter().enumerate() {
            let len = part.chars().count();
            if i + 1 == parts.len() {
                row += len / wrap_w;
                col_off = len % wrap_w;
            } else {
                row += (len.max(1) + wrap_w - 1) / wrap_w;
            }
        }
        let cx = inner.x + 2 + (col_off as u16).min(inner.width.saturating_sub(3));
        let cy = inner.y + (row as u16).min(inner.height.saturating_sub(1));
        f.set_cursor_position((cx, cy));
    }
}

fn render_slash_palette(
    f: &mut Frame,
    app: &App,
    composer_area: Rect,
    matches: &[&crate::app::SlashCommand],
    theme: &Theme,
) {
    let max_items = 7usize;
    let count = matches.len().min(max_items);
    let h = count as u16 + 2;
    if composer_area.y < h {
        return;
    }
    let popup = Rect::new(composer_area.x, composer_area.y - h, composer_area.width.min(64), h);
    f.render_widget(Clear, popup);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.border_focus))
        .style(Style::default().bg(theme.surface))
        .title(Span::styled(" Commands ", Style::default().fg(theme.accent_primary)));
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let selected = app.slash_idx.min(matches.len().saturating_sub(1));
    let lines: Vec<Line<'static>> = matches
        .iter()
        .take(max_items)
        .enumerate()
        .map(|(i, cmd)| {
            let active = i == selected;
            let bg = if active { theme.surface_alt } else { theme.surface };
            let name_style = Style::default()
                .fg(if active { theme.accent_primary } else { theme.fg })
                .bg(bg)
                .add_modifier(if active { Modifier::BOLD } else { Modifier::empty() });
            let left = format!(" {:<9} {:<9}", cmd.name, cmd.arg_hint);
            let used = left.chars().count() + cmd.desc.chars().count() + 1;
            let pad = (inner.width as usize).saturating_sub(used);
            Line::from(vec![
                Span::styled(left, name_style),
                Span::styled(cmd.desc.to_string(), Style::default().fg(theme.fg_muted).bg(bg)),
                Span::styled(" ".repeat(pad + 1), Style::default().bg(bg)),
            ])
        })
        .collect();

    f.render_widget(Paragraph::new(lines), inner);
}

fn render_jump_pill(f: &mut Frame, chat_area: Rect, theme: &Theme) {
    let label = " ↓ Jump to latest ";
    let w = label.chars().count() as u16;
    if chat_area.width < w + 2 || chat_area.height < 2 {
        return;
    }
    let rect = Rect::new(
        chat_area.x + (chat_area.width - w) / 2,
        chat_area.y + chat_area.height - 1,
        w,
        1,
    );
    f.render_widget(
        Paragraph::new(Span::styled(
            label,
            Style::default()
                .fg(theme.bg)
                .bg(theme.accent_primary)
                .add_modifier(Modifier::BOLD),
        )),
        rect,
    );
}

fn render_status_bar(f: &mut Frame, app: &App, area: Rect, theme: &Theme) {
    let (dot, mode_text, mode_color) = if app.demo_mode {
        ("○", "demo", theme.accent_warn)
    } else {
        ("●", "live", theme.accent_ok)
    };

    let mut left = vec![
        Span::styled(format!("{dot} {mode_text}"), Style::default().fg(mode_color)),
        Span::styled("  ·  ", Style::default().fg(theme.fg_dim)),
        Span::styled(app.config.model.clone(), Style::default().fg(theme.fg_muted)),
    ];
    if app.total_tokens > 0 {
        left.push(Span::styled("  ·  ", Style::default().fg(theme.fg_dim)));
        left.push(Span::styled(
            format!("{} tok", app.total_tokens),
            Style::default().fg(theme.fg_dim),
        ));
    }

    let right_text = if let Some(toast) = app.active_toast() {
        toast.to_string()
    } else {
        "Enter send · / cmds · Ctrl+K model · Ctrl+L clear · Ctrl+C quit".to_string()
    };
    let right_style = if app.active_toast().is_some() {
        Style::default().fg(theme.accent_primary).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme.fg_dim)
    };

    let left_w: usize = left.iter().map(|s| s.content.chars().count()).sum();
    let avail = (area.width as usize).saturating_sub(left_w + 2);
    let right_clamped = truncate_right(&right_text, avail);
    let gap = (area.width as usize).saturating_sub(left_w + right_clamped.chars().count());

    left.push(Span::raw(" ".repeat(gap)));
    left.push(Span::styled(right_clamped, right_style));
    f.render_widget(Paragraph::new(Line::from(left)), area);
}

fn render_model_picker(f: &mut Frame, app: &App, area: Rect, theme: &Theme) {
    let w = area.width.saturating_sub(6).clamp(36, 62);
    let h = (AVAILABLE_MODELS.len() as u16) + 4;
    let x = area.x + (area.width.saturating_sub(w)) / 2;
    let y = area.y + (area.height.saturating_sub(h)) / 2;
    let rect = Rect::new(x, y, w, h);

    f.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.border_focus))
        .style(Style::default().bg(theme.surface))
        .title(Span::styled(
            " ✦ Choose Gemini model ",
            Style::default().fg(theme.accent_primary).add_modifier(Modifier::BOLD),
        ))
        .title_bottom(Line::from(Span::styled(
            " ↑↓ move · Enter select · Esc close ",
            Style::default().fg(theme.fg_dim),
        )));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    let mut lines: Vec<Line<'static>> = Vec::new();
    lines.push(Line::default());
    for (i, (id, desc)) in AVAILABLE_MODELS.iter().enumerate() {
        let selected = i == app.model_idx;
        let current = *id == app.config.model;
        let bg = if selected { theme.surface_alt } else { theme.surface };
        let marker = if current { "● " } else { "  " };
        let prefix = format!(" {marker}{:<22} ", id);
        let used = prefix.chars().count() + desc.chars().count();
        let pad = (inner.width as usize).saturating_sub(used);
        lines.push(Line::from(vec![
            Span::styled(
                prefix,
                Style::default()
                    .fg(if selected { theme.accent_primary } else { theme.fg })
                    .bg(bg)
                    .add_modifier(if selected { Modifier::BOLD } else { Modifier::empty() }),
            ),
            Span::styled(
                (*desc).to_string(),
                Style::default().fg(theme.fg_muted).bg(bg),
            ),
            Span::styled(" ".repeat(pad), Style::default().bg(bg)),
        ]));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

fn wrap_input(text: &str, width: usize) -> Vec<String> {
    let w = width.max(8);
    let mut out = Vec::new();
    for line in text.split('\n') {
        if line.is_empty() {
            out.push(String::new());
            continue;
        }
        let chars: Vec<char> = line.chars().collect();
        for chunk in chars.chunks(w) {
            out.push(chunk.iter().collect());
        }
    }
    out
}

fn truncate_right(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars || max_chars <= 1 {
        return s.chars().take(max_chars).collect();
    }
    let mut out: String = s.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

fn truncate_left(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars || max_chars <= 1 {
        return s.to_string();
    }
    let skip = count - (max_chars - 1);
    let mut out = String::from("…");
    out.extend(s.chars().skip(skip));
    out
}
