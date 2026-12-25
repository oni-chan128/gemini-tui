use crate::theme::Theme;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

/// Render Markdown into wrapped `ratatui` lines tuned for Gemini-style reading.
pub fn render_markdown(text: &str, max_width: usize, theme: &Theme) -> Vec<Line<'static>> {
    let width = max_width.max(16);
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut in_code = false;
    let mut code_lang = String::new();
    let mut code_lines: Vec<String> = Vec::new();

    for raw in text.lines() {
        let trimmed = raw.trim_start();
        if let Some(rest) = trimmed.strip_prefix("```") {
            if in_code {
                push_code_block(&mut out, &code_lang, &code_lines, width, theme);
                code_lines.clear();
                code_lang.clear();
                in_code = false;
            } else {
                in_code = true;
                code_lang = rest.trim().to_string();
            }
            continue;
        }

        if in_code {
            code_lines.push(raw.to_string());
            continue;
        }

        if raw.trim().is_empty() {
            out.push(Line::default());
            continue;
        }

        if is_rule(raw.trim()) {
            let rule = "─".repeat(width.min(64));
            out.push(Line::from(Span::styled(rule, Style::default().fg(theme.border))));
            continue;
        }

        if let Some(h) = raw.strip_prefix("### ") {
            out.push(Line::from(Span::styled(
                h.to_string(),
                Style::default().fg(theme.accent_secondary).add_modifier(Modifier::BOLD),
            )));
            continue;
        }
        if let Some(h) = raw.strip_prefix("## ") {
            out.push(Line::from(Span::styled(
                h.to_string(),
                Style::default().fg(theme.accent_primary).add_modifier(Modifier::BOLD),
            )));
            continue;
        }
        if let Some(h) = raw.strip_prefix("# ") {
            let spans = theme.gradient_spans(h, 0.0, true);
            out.push(Line::from(spans));
            continue;
        }

        if let Some(q) = trimmed.strip_prefix("> ") {
            let inner = parse_inline(q, theme, Style::default().fg(theme.fg_muted).add_modifier(Modifier::ITALIC));
            let wrapped = wrap_spans(inner, width.saturating_sub(3));
            for line_spans in wrapped {
                let mut row = vec![Span::styled("│ ".to_string(), Style::default().fg(theme.accent_secondary))];
                row.extend(line_spans);
                out.push(Line::from(row));
            }
            continue;
        }

        if let Some((indent, marker, body)) = parse_list_item(raw) {
            let lead_width = indent + marker.chars().count() + 1;
            let first_prefix = format!("{}{} ", " ".repeat(indent), marker);
            let cont_prefix = " ".repeat(lead_width);
            let spans = parse_inline(body, theme, Style::default().fg(theme.fg));
            let wrapped = wrap_spans(spans, width.saturating_sub(lead_width).max(10));
            for (idx, line_spans) in wrapped.into_iter().enumerate() {
                let mut row = Vec::with_capacity(line_spans.len() + 1);
                if idx == 0 {
                    row.push(Span::styled(
                        first_prefix.clone(),
                        Style::default().fg(theme.accent_primary).add_modifier(Modifier::BOLD),
                    ));
                } else {
                    row.push(Span::raw(cont_prefix.clone()));
                }
                row.extend(line_spans);
                out.push(Line::from(row));
            }
            continue;
        }

        let spans = parse_inline(raw, theme, Style::default().fg(theme.fg));
        for line_spans in wrap_spans(spans, width) {
            out.push(Line::from(line_spans));
        }
    }

    // Flush unclosed fenced code blocks gracefully during live streaming.
    if in_code {
        push_code_block(&mut out, &code_lang, &code_lines, width, theme);
    }

    out
}

fn is_rule(s: &str) -> bool {
    if s.len() < 3 {
        return false;
    }
    let ch = s.chars().next().unwrap();
    (ch == '-' || ch == '*' || ch == '_') && s.chars().all(|c| c == ch || c == ' ')
}

fn parse_list_item(raw: &str) -> Option<(usize, String, &str)> {
    let indent = raw.len() - raw.trim_start_matches(' ').len();
    let trimmed = &raw[indent..];
    for bullet in ["- ", "* ", "+ "] {
        if let Some(body) = trimmed.strip_prefix(bullet) {
            return Some((indent, "•".to_string(), body));
        }
    }
    let bytes = trimmed.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i > 0 && i + 1 < bytes.len() && (bytes[i] == b'.' || bytes[i] == b')') && bytes[i + 1] == b' ' {
        let marker = format!("{}.", &trimmed[..i]);
        return Some((indent, marker, &trimmed[i + 2..]));
    }
    None
}

fn push_code_block(
    out: &mut Vec<Line<'static>>,
    lang: &str,
    lines: &[String],
    width: usize,
    theme: &Theme,
) {
    let box_w = width.max(20);
    let label = if lang.is_empty() { "code" } else { lang };
    let header_left = format!(" {} ", label);
    let fill = box_w.saturating_sub(header_left.chars().count() + 1);
    out.push(Line::from(vec![
        Span::styled(
            "╭".to_string(),
            Style::default().fg(theme.border).bg(theme.code_header_bg),
        ),
        Span::styled(
            header_left,
            Style::default()
                .fg(theme.accent_primary)
                .bg(theme.code_header_bg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "─".repeat(fill),
            Style::default().fg(theme.border).bg(theme.code_header_bg),
        ),
    ]));

    let inner_w = box_w.saturating_sub(3).max(12);
    for line in lines {
        let indent_len = line.len() - line.trim_start_matches(' ').len();
        let indent_str = " ".repeat(indent_len.min(inner_w.saturating_sub(4)));
        let highlighted = highlight_code_line(line.trim_start_matches(' '), lang, theme);
        let code_w = inner_w.saturating_sub(indent_str.len()).max(8);
        let wrapped = wrap_spans(highlighted, code_w);
        if wrapped.is_empty() {
            out.push(Line::from(vec![
                Span::styled("│ ".to_string(), Style::default().fg(theme.border).bg(theme.code_bg)),
                Span::styled(" ".repeat(inner_w + 1), Style::default().bg(theme.code_bg)),
            ]));
            continue;
        }
        for wline in wrapped {
            let used: usize = indent_str.len() + wline.iter().map(|s| s.content.chars().count()).sum::<usize>();
            let pad = inner_w.saturating_sub(used) + 1;
            let mut row = Vec::with_capacity(wline.len() + 3);
            row.push(Span::styled("│ ".to_string(), Style::default().fg(theme.border).bg(theme.code_bg)));
            if !indent_str.is_empty() {
                row.push(Span::styled(indent_str.clone(), Style::default().bg(theme.code_bg)));
            }
            for mut s in wline {
                s.style = s.style.bg(theme.code_bg);
                row.push(s);
            }
            row.push(Span::styled(" ".repeat(pad), Style::default().bg(theme.code_bg)));
            out.push(Line::from(row));
        }
    }

    out.push(Line::from(Span::styled(
        format!("╰{}", "─".repeat(box_w.saturating_sub(1))),
        Style::default().fg(theme.border),
    )));
}

fn highlight_code_line(line: &str, lang: &str, theme: &Theme) -> Vec<Span<'static>> {
    let trimmed = line.trim_start();
    if trimmed.starts_with("//")
        || trimmed.starts_with("--")
        || (trimmed.starts_with('#')
            && matches!(lang, "py" | "python" | "sh" | "bash" | "zsh" | "yaml" | "yml" | "toml" | ""))
    {
        return vec![Span::styled(
            line.to_string(),
            Style::default().fg(theme.code_comment).add_modifier(Modifier::ITALIC),
        )];
    }

    let mut spans = Vec::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        // Line comment mid-line.
        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            let rest: String = chars[i..].iter().collect();
            spans.push(Span::styled(
                rest,
                Style::default().fg(theme.code_comment).add_modifier(Modifier::ITALIC),
            ));
            break;
        }
        // Quoted strings.
        if ch == '"' || ch == '\'' {
            let quote = ch;
            let start = i;
            i += 1;
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 2;
                    continue;
                }
                if chars[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            spans.push(Span::styled(s, Style::default().fg(theme.code_string)));
            continue;
        }
        // Numbers.
        if ch.is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '.' || chars[i] == '_') {
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            spans.push(Span::styled(s, Style::default().fg(theme.code_number)));
            continue;
        }
        // Identifiers / keywords / types.
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let style = if is_keyword(&word) {
                Style::default().fg(theme.code_keyword).add_modifier(Modifier::BOLD)
            } else if word.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                Style::default().fg(theme.code_type)
            } else {
                Style::default().fg(theme.fg)
            };
            spans.push(Span::styled(word, style));
            continue;
        }
        let start = i;
        while i < chars.len()
            && !chars[i].is_ascii_alphanumeric()
            && chars[i] != '_'
            && chars[i] != '"'
            && chars[i] != '\''
            && !(chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '/')
        {
            i += 1;
        }
        let s: String = chars[start..i].iter().collect();
        spans.push(Span::styled(s, Style::default().fg(theme.fg_muted)));
    }

    spans
}

fn is_keyword(w: &str) -> bool {
    matches!(
        w,
        "fn" | "let"
            | "mut"
            | "const"
            | "pub"
            | "use"
            | "mod"
            | "struct"
            | "enum"
            | "impl"
            | "trait"
            | "match"
            | "if"
            | "else"
            | "for"
            | "while"
            | "loop"
            | "return"
            | "async"
            | "await"
            | "def"
            | "class"
            | "import"
            | "from"
            | "function"
            | "export"
            | "var"
            | "true"
            | "false"
            | "null"
            | "None"
            | "Some"
            | "Ok"
            | "Err"
            | "self"
            | "Self"
            | "in"
            | "where"
            | "break"
            | "continue"
    )
}

fn parse_inline(text: &str, theme: &Theme, base: Style) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut buf = String::new();
    let mut i = 0;

    while i < chars.len() {
        // Inline code: `...`
        if chars[i] == '`' {
            if let Some(end) = find_char(&chars, '`', i + 1) {
                flush_buf(&mut spans, &mut buf, base);
                let code: String = chars[i + 1..end].iter().collect();
                spans.push(Span::styled(
                    format!(" {} ", code),
                    Style::default().fg(theme.code_type).bg(theme.surface_alt),
                ));
                i = end + 1;
                continue;
            }
        }
        // Bold: **...**
        if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '*' {
            if let Some(end) = find_double(&chars, '*', i + 2) {
                flush_buf(&mut spans, &mut buf, base);
                let content: String = chars[i + 2..end].iter().collect();
                spans.push(Span::styled(
                    content,
                    base.add_modifier(Modifier::BOLD),
                ));
                i = end + 2;
                continue;
            }
        }
        // Italic: *...*
        if chars[i] == '*' {
            if let Some(end) = find_char(&chars, '*', i + 1) {
                if end > i + 1 {
                    flush_buf(&mut spans, &mut buf, base);
                    let content: String = chars[i + 1..end].iter().collect();
                    spans.push(Span::styled(
                        content,
                        base.add_modifier(Modifier::ITALIC),
                    ));
                    i = end + 1;
                    continue;
                }
            }
        }
        buf.push(chars[i]);
        i += 1;
    }

    flush_buf(&mut spans, &mut buf, base);
    spans
}

fn find_char(chars: &[char], target: char, start: usize) -> Option<usize> {
    (start..chars.len()).find(|&idx| chars[idx] == target)
}

fn find_double(chars: &[char], target: char, start: usize) -> Option<usize> {
    let mut idx = start;
    while idx + 1 < chars.len() {
        if chars[idx] == target && chars[idx + 1] == target {
            return Some(idx);
        }
        idx += 1;
    }
    None
}

fn flush_buf(spans: &mut Vec<Span<'static>>, buf: &mut String, style: Style) {
    if !buf.is_empty() {
        spans.push(Span::styled(std::mem::take(buf), style));
    }
}

pub fn wrap_spans(spans: Vec<Span<'static>>, max_width: usize) -> Vec<Vec<Span<'static>>> {
    let width = max_width.max(8);
    let mut lines: Vec<Vec<Span<'static>>> = Vec::new();
    let mut current: Vec<Span<'static>> = Vec::new();
    let mut cur_len = 0usize;

    for span in spans {
        let style = span.style;
        let text = span.content.into_owned();
        let mut word = String::new();

        for ch in text.chars() {
            if ch.is_whitespace() {
                push_token(&mut lines, &mut current, &mut cur_len, &word, style, width);
                word.clear();
                if cur_len > 0 && cur_len < width {
                    current.push(Span::styled(" ".to_string(), style));
                    cur_len += 1;
                } else if cur_len >= width {
                    lines.push(std::mem::take(&mut current));
                    cur_len = 0;
                }
            } else {
                word.push(ch);
            }
        }
        if !word.is_empty() {
            push_token(&mut lines, &mut current, &mut cur_len, &word, style, width);
        }
    }

    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn push_token(
    lines: &mut Vec<Vec<Span<'static>>>,
    current: &mut Vec<Span<'static>>,
    cur_len: &mut usize,
    word: &str,
    style: Style,
    width: usize,
) {
    if word.is_empty() {
        return;
    }
    let wlen = word.chars().count();
    if *cur_len > 0 && *cur_len + wlen > width {
        lines.push(std::mem::take(current));
        *cur_len = 0;
    }
    if wlen <= width {
        current.push(Span::styled(word.to_string(), style));
        *cur_len += wlen;
    } else {
        // Hard-wrap tokens longer than the line width (e.g. URLs, hashes).
        let mut chunk = String::new();
        for ch in word.chars() {
            if *cur_len + chunk.chars().count() >= width && !chunk.is_empty() {
                current.push(Span::styled(std::mem::take(&mut chunk), style));
                lines.push(std::mem::take(current));
                *cur_len = 0;
            }
            chunk.push(ch);
        }
        if !chunk.is_empty() {
            *cur_len += chunk.chars().count();
            current.push(Span::styled(chunk, style));
        }
    }
}
