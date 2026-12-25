use crate::app::{ActionChipKind, App, ChipHit, Overlay, Role, TabHit};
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
    app.tab_hits.clear();
    app.new_tab_hit = None;
    app.jump_pill_hit = None;
    app.hero_chip_hits.clear();

    let area = f.area();
    let theme = app.theme;

    f.render_widget(Block::default().style(Style::default().bg(theme.bg)), area);

    let col = centered_column(area, MAX_CONTENT_WIDTH);
    let composer_h = composer_height(app, col.width);

    // Compact layout rhythm:
    //   1 line header  |  1 line tab strip  |  flexible body  |  composer  |  1 line status
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(4),
            Constraint::Length(composer_h),
            Constraint::Length(1),
        ])
        .split(col);

    render_top_bar(f, app, chunks[0], &theme);
    render_tab_bar(f, app, chunks[1], &theme);

    let has_messages = !app.current().messages.is_empty();
    if has_messages {
        render_chat(f, app, chunks[2], &theme);
    } else {
        render_hero(f, app, chunks[2], &theme);
    }

    render_composer(f, app, chunks[3], &theme);
    render_status_bar(f, app, chunks[4], &theme);

    let matches = app.slash_matches();
    if !matches.is_empty() && app.overlay == Overlay::None {
        render_slash_palette(f, app, chunks[3], &matches, &theme);
    }

    if has_messages && !app.current().auto_scroll && app.current().max_scroll > 0 {
        let hit = render_jump_pill(f, chunks[2], &theme);
        app.jump_pill_hit = hit;
    }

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

fn motion_phase(app: &App, speed: f32) -> f32 {
    if app.config.reduced_motion {
        0.0
    } else {
        (app.tick as f32 * speed) % 1.0
    }
}

fn render_top_bar(f: &mut Frame, app: &App, area: Rect, theme: &Theme) {
    let phase = motion_phase(app, 0.018);
    let mut left: Vec<Span<'static>> = Vec::new();
    left.extend(theme.gradient_spans("✦ gemini", phase, true));
    if area.width >= 48 {
        let max_cwd = (area.width as usize).saturating_sub(44).clamp(12, 34);
        left.push(Span::styled("  ·  ".to_string(), Style::default().fg(theme.fg_dim)));
        left.push(Span::styled(
            truncate_left(&app.cwd_label, max_cwd),
            Style::default().fg(theme.fg_muted),
        ));
    }

    let mut right_parts: Vec<Span<'static>> = Vec::new();
    if let Some(ref br) = app.git_branch {
        if area.width >= 56 {
            right_parts.push(Span::styled(
                format!("⎇ {}", truncate_right(br, 16)),
                Style::default().fg(theme.accent_secondary),
            ));
            if area.width >= 76 {
                right_parts.push(Span::styled("  ·  ".to_string(), Style::default().fg(theme.fg_dim)));
            }
        }
    }
    if area.width >= 76 {
        right_parts.push(Span::styled(
            theme.kind.name().to_string(),
            Style::default().fg(theme.fg_dim),
        ));
    }

    let right_w: usize = right_parts.iter().map(|s| s.content.chars().count()).sum();
    let left_w: usize = left.iter().map(|s| s.content.chars().count()).sum();
    let gap = (area.width as usize).saturating_sub(left_w + right_w);

    let mut spans = left;
    spans.push(Span::raw(" ".repeat(gap)));
    spans.extend(right_parts);
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

/// Calm, compact multi-tab strip with clear non-color active state,
/// streaming/unread badges, and clickable `×` close + `+` new controls.
fn render_tab_bar(f: &mut Frame, app: &mut App, area: Rect, theme: &Theme) {
    let mut x = area.x;
    let max_x = area.x + area.width;
    let add_w = 3u16; // " + "
    let tab_budget_end = max_x.saturating_sub(add_w + 1);

    let title_cap = match (area.width, app.tabs.len()) {
        (w, n) if w < 60 && n > 2 => 8,
        (w, _) if w < 70 => 12,
        (_, n) if n >= 5 => 12,
        _ => 18,
    };

    let mut spans: Vec<Span<'static>> = Vec::new();

    for (i, tab) in app.tabs.iter().enumerate() {
        let active = i == app.active_tab;
        let state_badge = if tab.is_streaming {
            if app.config.reduced_motion {
                "● "
            } else {
                match (app.tick as usize / 2) % 4 {
                    0 => "✦ ",
                    1 => "✧ ",
                    2 => "⋆ ",
                    _ => "✶ ",
                }
            }
        } else if tab.unread {
            "• "
        } else {
            ""
        };

        let num = format!("{} ", i + 1);
        let label = truncate_right(&tab.title, title_cap);
        let close_txt = " × ";
        let chip_text = format!(" {num}{state_badge}{label}{close_txt}");
        let chip_w = chip_text.chars().count() as u16;

        if x + chip_w > tab_budget_end && i > 0 {
            let overflow = format!(" +{} ", app.tabs.len() - i);
            spans.push(Span::styled(overflow, Style::default().fg(theme.fg_dim)));
            x += 4;
            break;
        }

        let (bg, fg, num_fg, mod_flags) = if active {
            (theme.surface_alt, theme.fg, theme.accent_primary, Modifier::BOLD | Modifier::UNDERLINED)
        } else {
            (theme.bg, theme.fg_muted, theme.fg_dim, Modifier::empty())
        };

        let badge_fg = if tab.is_streaming {
            theme.accent_primary
        } else {
            theme.accent_ok
        };

        spans.push(Span::styled(" ".to_string(), Style::default().bg(bg)));
        spans.push(Span::styled(
            num,
            Style::default().fg(num_fg).bg(bg).add_modifier(if active { Modifier::BOLD } else { Modifier::empty() }),
        ));
        if !state_badge.is_empty() {
            spans.push(Span::styled(state_badge.to_string(), Style::default().fg(badge_fg).bg(bg)));
        }
        spans.push(Span::styled(
            label,
            Style::default().fg(fg).bg(bg).add_modifier(mod_flags),
        ));
        spans.push(Span::styled(
            close_txt.to_string(),
            Style::default().fg(theme.fg_dim).bg(bg),
        ));

        let close_x = x + chip_w.saturating_sub(close_txt.chars().count() as u16);
        app.tab_hits.push(TabHit {
            index: i,
            area: Rect::new(x, area.y, chip_w, 1),
            close_area: Rect::new(close_x, area.y, close_txt.chars().count() as u16, 1),
        });
        x += chip_w;

        // Hairline spacer between tabs.
        if x + 1 < tab_budget_end {
            spans.push(Span::styled(" ".to_string(), Style::default().bg(theme.bg)));
            x += 1;
        }
    }

    // Trailing "+ New tab" button.
    let add_rect = Rect::new(x, area.y, add_w, 1);
    app.new_tab_hit = Some(add_rect);
    spans.push(Span::styled(
        " + ".to_string(),
        Style::default()
            .fg(theme.accent_primary)
            .bg(theme.surface)
            .add_modifier(Modifier::BOLD),
    ));
    x += add_w;

    // Subtle hairline fills remainder of the strip for clean horizontal alignment.
    let rem = max_x.saturating_sub(x) as usize;
    if rem > 0 {
        spans.push(Span::styled(
            format!(" {}", "─".repeat(rem.saturating_sub(1))),
            Style::default().fg(theme.border),
        ));
    }

    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

/// Calm, focused empty state with zero redundant ASCII art and real interactive chips.
fn render_hero(f: &mut Frame, app: &mut App, area: Rect, theme: &Theme) {
    let phase = motion_phase(app, 0.015);
    let compact = area.height < 13;

    let hero_h = if compact { 4u16 } else { 8u16 };
    let top_pad = area.height.saturating_sub(hero_h) / 2;

    let mut lines: Vec<Line<'static>> = Vec::new();
    for _ in 0..top_pad {
        lines.push(Line::default());
    }

    // Single focal brand mark — restrained, unmistakable Gemini identity.
    let mut brand = theme.gradient_spans("✦  gemini", phase, true);
    brand.push(Span::styled(
        "  terminal".to_string(),
        Style::default().fg(theme.fg_muted),
    ));
    lines.push(Line::from(brand));
    lines.push(Line::default());

    let mode_label = if app.demo_mode { "demo preview" } else { "live stream" };
    let sub = format!("{}  ·  {}  ·  {} tab{}", app.config.model, mode_label, app.tabs.len(), if app.tabs.len() == 1 { "" } else { "s" });
    lines.push(Line::from(Span::styled(
        sub,
        Style::default().fg(theme.fg_dim),
    )));

    if !compact {
        lines.push(Line::default());
        lines.push(Line::from(Span::styled(
            "Ask a question below, or pick an action:",
            Style::default().fg(theme.fg_muted),
        )));
    }

    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), area);

    // Real interactive action chips (clickable + keyboard equivalents).
    if area.height >= 11 && area.width >= 50 {
        let chip_y = area.y + top_pad + 6;
        if chip_y + 2 < area.y + area.height {
            let chips: &[(ActionChipKind, &str, &str)] = if area.width >= 76 {
                &[
                    (ActionChipKind::NewTab, "Ctrl+T", "New tab"),
                    (ActionChipKind::Models, "Ctrl+K", "Models"),
                    (ActionChipKind::Theme, "/theme", "Theme"),
                    (ActionChipKind::KeyHint, "/key", "API key"),
                ]
            } else {
                &[
                    (ActionChipKind::NewTab, "Ctrl+T", "Tab"),
                    (ActionChipKind::Models, "Ctrl+K", "Model"),
                    (ActionChipKind::KeyHint, "/key", "Key"),
                ]
            };

            let strip_w = area.width.min(72);
            let strip_x = area.x + (area.width - strip_w) / 2;
            let strip = Rect::new(strip_x, chip_y, strip_w, 3);
            let constraints: Vec<Constraint> = chips
                .iter()
                .map(|_| Constraint::Ratio(1, chips.len() as u32))
                .collect();
            let cols = Layout::default()
                .direction(Direction::Horizontal)
                .constraints(constraints)
                .split(strip);

            for (rect, (kind, key, label)) in cols.iter().zip(chips.iter()) {
                let inner = Rect::new(rect.x + 1, rect.y, rect.width.saturating_sub(2), rect.height);
                app.hero_chip_hits.push(ChipHit { area: inner, kind: *kind });
                let block = Block::default()
                    .style(Style::default().bg(theme.surface))
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(theme.border));
                let card = Paragraph::new(Line::from(vec![
                    Span::styled(
                        format!("{key} "),
                        Style::default()
                            .fg(theme.accent_primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(*label, Style::default().fg(theme.fg)),
                ]))
                .alignment(Alignment::Center)
                .block(block);
                f.render_widget(card, inner);
            }
        }
    }
}

fn render_chat(f: &mut Frame, app: &mut App, area: Rect, theme: &Theme) {
    let reduced = app.config.reduced_motion;
    let tick = app.tick;
    let inner_w = area.width.saturating_sub(2).max(20) as usize;
    let tab = app.current();
    let mut lines: Vec<Line<'static>> = Vec::new();
    let msg_count = tab.messages.len();

    // Small breathing margin above first message.
    lines.push(Line::default());

    for (idx, msg) in tab.messages.iter().enumerate() {
        let is_last = idx + 1 == msg_count;
        match msg.role {
            Role::User => {
                // Full aligned pill width minus left bar ("▎ ") and right pad (1).
                let content_w = inner_w.saturating_sub(4).max(12);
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

                for l in raw_lines {
                    let used: usize = l.spans.iter().map(|s| s.content.chars().count()).sum();
                    let pad = content_w.saturating_sub(used) + 1;
                    let mut spans = vec![Span::styled(
                        "▎ ",
                        Style::default().fg(theme.accent_primary).bg(theme.surface),
                    )];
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
                let streaming_this = is_last && tab.is_streaming;
                let phase = if reduced { 0.0 } else { (tick as f32 * 0.08) % 1.0 };

                let mut header = if streaming_this {
                    let spin = if reduced {
                        "●"
                    } else {
                        SPINNER_FRAMES[(tick as usize / 2) % SPINNER_FRAMES.len()]
                    };
                    let mut s = theme.gradient_spans(&format!("{spin} "), phase, true);
                    s.extend(theme.gradient_spans("gemini", phase + 0.2, true));
                    let elapsed = tab
                        .stream_started
                        .map(|t| t.elapsed().as_secs_f32())
                        .unwrap_or(0.0);
                    s.push(Span::styled(
                        format!("  ·  streaming {:.1}s", elapsed),
                        Style::default().fg(theme.fg_dim),
                    ));
                    s
                } else {
                    let mut s = vec![Span::styled(
                        "✦ ".to_string(),
                        Style::default()
                            .fg(if msg.is_error {
                                theme.accent_err
                            } else {
                                theme.accent_primary
                            })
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
                        "  Waiting for response…",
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
                    // Recovery guidance per design-principles error-state check.
                    lines.push(Line::from(Span::styled(
                        "  Recovery: verify your network or run /key to update your API key.",
                        Style::default().fg(theme.fg_dim),
                    )));
                } else {
                    let md_lines = render_markdown(&msg.text, inner_w.saturating_sub(3), theme);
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

    let scroll = {
        let t = app.current_mut();
        t.max_scroll = max_scroll;
        if t.auto_scroll || t.scroll > max_scroll {
            t.scroll = max_scroll;
        }
        t.scroll
    };

    f.render_widget(Paragraph::new(lines).scroll((scroll, 0)), area);

    if max_scroll > 0 && area.width > 4 {
        let rail_x = area.x + area.width - 1;
        let thumb_h = ((visible as f32 / total_lines as f32) * visible as f32)
            .ceil()
            .max(1.0) as u16;
        let track = visible.saturating_sub(thumb_h);
        let thumb_y = area.y + ((scroll as f32 / max_scroll as f32) * track as f32).round() as u16;
        for row in 0..visible {
            let y = area.y + row;
            let is_thumb = y >= thumb_y && y < thumb_y + thumb_h;
            let ch = if is_thumb { "┃" } else { "│" };
            let color = if is_thumb {
                theme.accent_primary
            } else {
                theme.border
            };
            f.render_widget(
                Paragraph::new(Span::styled(ch, Style::default().fg(color))),
                Rect::new(rail_x, y, 1, 1),
            );
        }
    }
}

fn render_composer(f: &mut Frame, app: &App, area: Rect, theme: &Theme) {
    let tab = app.current();
    let border_color = if app.input_is_secret() {
        theme.accent_warn
    } else if tab.is_streaming {
        theme.accent_secondary
    } else {
        theme.border_focus
    };

    let title_span = if app.input_is_secret() {
        Span::styled(
            " API key (hidden) ",
            Style::default()
                .fg(theme.accent_warn)
                .add_modifier(Modifier::BOLD),
        )
    } else if tab.is_streaming {
        Span::styled(
            " Streaming · Esc to stop · Ctrl+T new tab ",
            Style::default().fg(theme.accent_secondary),
        )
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
        let hint = if inner.width >= 44 {
            "Message Gemini, or type / for commands…"
        } else {
            "Message or / commands…"
        };
        Paragraph::new(Line::from(vec![
            Span::styled(
                "❯ ",
                Style::default()
                    .fg(theme.accent_primary)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(hint, Style::default().fg(theme.fg_dim)),
        ]))
    } else {
        let wrapped = wrap_input(&display, inner.width.saturating_sub(3) as usize);
        let lines: Vec<Line<'static>> = wrapped
            .into_iter()
            .enumerate()
            .map(|(i, l)| {
                let prefix = if i == 0 {
                    Span::styled(
                        "❯ ",
                        Style::default()
                            .fg(theme.accent_primary)
                            .add_modifier(Modifier::BOLD),
                    )
                } else {
                    Span::raw("  ")
                };
                Line::from(vec![prefix, Span::styled(l, Style::default().fg(theme.fg))])
            })
            .collect();
        Paragraph::new(lines)
    };
    f.render_widget(content, inner);

    if app.overlay == Overlay::None && inner.width > 2 && inner.height > 0 {
        let before = if app.input_is_secret() {
            let masked = app.masked_input();
            let char_idx = tab.input[..tab.cursor].chars().count();
            masked.chars().take(char_idx).collect::<String>()
        } else {
            tab.input[..tab.cursor].to_string()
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
    let max_items = 8usize;
    let count = matches.len().min(max_items);
    let h = count as u16 + 2;
    if composer_area.y < h {
        return;
    }
    let popup = Rect::new(
        composer_area.x,
        composer_area.y - h,
        composer_area.width.min(68),
        h,
    );
    f.render_widget(Clear, popup);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.border_focus))
        .style(Style::default().bg(theme.surface))
        .title(Span::styled(
            " Commands · ↑↓ move · Tab fill · Enter run ",
            Style::default().fg(theme.accent_primary),
        ));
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
                .add_modifier(if active {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                });
            let lead = if active { "▸ " } else { "  " };
            let left = format!("{lead}{:<8} {:<9}", cmd.name, cmd.arg_hint);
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

fn render_jump_pill(f: &mut Frame, chat_area: Rect, theme: &Theme) -> Option<Rect> {
    let label = " ↓ Latest (Ctrl+G) ";
    let w = label.chars().count() as u16;
    if chat_area.width < w + 2 || chat_area.height < 2 {
        return None;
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
    Some(rect)
}

/// Responsive status bar: sheds secondary shortcuts cleanly at narrower widths
/// instead of clipping words mid-character.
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
    let tokens = app.current().total_tokens;
    if tokens > 0 && area.width >= 56 {
        left.push(Span::styled("  ·  ", Style::default().fg(theme.fg_dim)));
        left.push(Span::styled(
            format!("{tokens} tok"),
            Style::default().fg(theme.fg_dim),
        ));
    }

    let left_w: usize = left.iter().map(|s| s.content.chars().count()).sum();
    let avail = (area.width as usize).saturating_sub(left_w + 2);

    let (right_text, right_style) = if let Some(toast) = app.active_toast() {
        (
            truncate_right(toast, avail),
            Style::default()
                .fg(theme.accent_primary)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        let hints = if avail >= 56 {
            "Ctrl+T tab · Ctrl+X close · Ctrl+K model · / cmds · Ctrl+C quit"
        } else if avail >= 38 {
            "Ctrl+T tab · Ctrl+X close · / cmds"
        } else if avail >= 18 {
            "/ cmds · Ctrl+C"
        } else {
            ""
        };
        (hints.to_string(), Style::default().fg(theme.fg_dim))
    };

    let gap = (area.width as usize).saturating_sub(left_w + right_text.chars().count());
    left.push(Span::raw(" ".repeat(gap)));
    left.push(Span::styled(right_text, right_style));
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
            Style::default()
                .fg(theme.accent_primary)
                .add_modifier(Modifier::BOLD),
        ))
        .title_bottom(Line::from(Span::styled(
            " ↑↓ move · Enter select · Esc close ",
            Style::default().fg(theme.fg_dim),
        )));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    let mut lines: Vec<Line<'static>> = vec![Line::default()];
    for (i, (id, desc)) in AVAILABLE_MODELS.iter().enumerate() {
        let selected = i == app.model_idx;
        let current = *id == app.config.model;
        let bg = if selected { theme.surface_alt } else { theme.surface };
        let marker = if current { "● " } else { "  " };
        let pointer = if selected { "▸" } else { " " };
        let prefix = format!("{pointer} {marker}{:<22} ", id);
        let used = prefix.chars().count() + desc.chars().count();
        let pad = (inner.width as usize).saturating_sub(used);
        lines.push(Line::from(vec![
            Span::styled(
                prefix,
                Style::default()
                    .fg(if selected {
                        theme.accent_primary
                    } else {
                        theme.fg
                    })
                    .bg(bg)
                    .add_modifier(if selected {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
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
