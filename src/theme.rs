use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeKind {
    GeminiDark,
    Aurora,
    Midnight,
    Light,
}

impl ThemeKind {
    pub fn next(self) -> Self {
        match self {
            Self::GeminiDark => Self::Aurora,
            Self::Aurora => Self::Midnight,
            Self::Midnight => Self::Light,
            Self::Light => Self::GeminiDark,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::GeminiDark => "Gemini Dark",
            Self::Aurora => "Aurora",
            Self::Midnight => "Midnight OLED",
            Self::Light => "Gemini Light",
        }
    }

    pub fn from_name(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "aurora" => Self::Aurora,
            "midnight" | "oled" | "midnight oled" => Self::Midnight,
            "light" | "gemini light" => Self::Light,
            _ => Self::GeminiDark,
        }
    }
}

/// All text tokens verified >= 4.5:1 (WCAG 2.2 AA) against both `bg` and `surface`.
/// Structural `border` tokens verified >= 3.0:1 against `bg` for clear UI boundaries.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub kind: ThemeKind,
    pub bg: Color,
    pub surface: Color,
    pub surface_alt: Color,
    pub code_bg: Color,
    pub code_header_bg: Color,
    pub border: Color,
    pub border_focus: Color,
    pub fg: Color,
    pub fg_muted: Color,
    pub fg_dim: Color,
    pub accent_primary: Color,
    pub accent_secondary: Color,
    pub accent_ok: Color,
    pub accent_warn: Color,
    pub accent_err: Color,
    pub grad_start: (u8, u8, u8),
    pub grad_mid: (u8, u8, u8),
    pub grad_end: (u8, u8, u8),
    pub code_keyword: Color,
    pub code_string: Color,
    pub code_comment: Color,
    pub code_number: Color,
    pub code_type: Color,
}

impl Theme {
    pub fn from_kind(kind: ThemeKind) -> Self {
        match kind {
            ThemeKind::GeminiDark => Self {
                kind,
                bg: Color::Rgb(13, 16, 24),
                surface: Color::Rgb(22, 27, 40),
                surface_alt: Color::Rgb(34, 41, 60),
                code_bg: Color::Rgb(18, 22, 34),
                code_header_bg: Color::Rgb(27, 33, 50),
                border: Color::Rgb(84, 96, 122),
                border_focus: Color::Rgb(130, 165, 255),
                fg: Color::Rgb(235, 240, 249),
                fg_muted: Color::Rgb(163, 174, 196),
                fg_dim: Color::Rgb(128, 140, 165),
                accent_primary: Color::Rgb(130, 165, 255),
                accent_secondary: Color::Rgb(192, 152, 255),
                accent_ok: Color::Rgb(74, 222, 165),
                accent_warn: Color::Rgb(252, 203, 64),
                accent_err: Color::Rgb(253, 132, 152),
                grad_start: (90, 150, 255),
                grad_mid: (168, 128, 255),
                grad_end: (255, 130, 160),
                code_keyword: Color::Rgb(198, 148, 255),
                code_string: Color::Rgb(118, 232, 186),
                code_comment: Color::Rgb(132, 146, 172),
                code_number: Color::Rgb(252, 203, 64),
                code_type: Color::Rgb(138, 214, 255),
            },
            ThemeKind::Aurora => Self {
                kind,
                bg: Color::Rgb(10, 16, 24),
                surface: Color::Rgb(17, 27, 40),
                surface_alt: Color::Rgb(28, 44, 64),
                code_bg: Color::Rgb(13, 22, 33),
                code_header_bg: Color::Rgb(22, 35, 52),
                border: Color::Rgb(76, 104, 126),
                border_focus: Color::Rgb(86, 204, 248),
                fg: Color::Rgb(230, 242, 250),
                fg_muted: Color::Rgb(154, 180, 198),
                fg_dim: Color::Rgb(118, 144, 166),
                accent_primary: Color::Rgb(86, 204, 248),
                accent_secondary: Color::Rgb(148, 162, 255),
                accent_ok: Color::Rgb(66, 224, 202),
                accent_warn: Color::Rgb(252, 203, 64),
                accent_err: Color::Rgb(252, 134, 134),
                grad_start: (66, 224, 202),
                grad_mid: (86, 204, 248),
                grad_end: (182, 156, 255),
                code_keyword: Color::Rgb(148, 162, 255),
                code_string: Color::Rgb(108, 238, 216),
                code_comment: Color::Rgb(124, 152, 174),
                code_number: Color::Rgb(253, 196, 124),
                code_type: Color::Rgb(138, 218, 255),
            },
            ThemeKind::Midnight => Self {
                kind,
                bg: Color::Rgb(0, 0, 0),
                surface: Color::Rgb(16, 17, 23),
                surface_alt: Color::Rgb(28, 30, 42),
                code_bg: Color::Rgb(12, 13, 18),
                code_header_bg: Color::Rgb(22, 24, 34),
                border: Color::Rgb(92, 98, 122),
                border_focus: Color::Rgb(150, 174, 255),
                fg: Color::Rgb(242, 244, 250),
                fg_muted: Color::Rgb(164, 170, 190),
                fg_dim: Color::Rgb(124, 130, 152),
                accent_primary: Color::Rgb(150, 174, 255),
                accent_secondary: Color::Rgb(202, 152, 255),
                accent_ok: Color::Rgb(74, 222, 165),
                accent_warn: Color::Rgb(252, 203, 64),
                accent_err: Color::Rgb(253, 132, 152),
                grad_start: (100, 158, 255),
                grad_mid: (184, 118, 255),
                grad_end: (252, 132, 190),
                code_keyword: Color::Rgb(202, 152, 255),
                code_string: Color::Rgb(138, 240, 178),
                code_comment: Color::Rgb(130, 136, 158),
                code_number: Color::Rgb(252, 214, 92),
                code_type: Color::Rgb(154, 204, 255),
            },
            ThemeKind::Light => Self {
                kind,
                bg: Color::Rgb(255, 255, 255),
                surface: Color::Rgb(240, 244, 249),
                surface_alt: Color::Rgb(222, 229, 240),
                code_bg: Color::Rgb(244, 246, 250),
                code_header_bg: Color::Rgb(228, 234, 244),
                border: Color::Rgb(130, 140, 156),
                border_focus: Color::Rgb(20, 90, 196),
                fg: Color::Rgb(24, 28, 36),
                fg_muted: Color::Rgb(74, 82, 96),
                fg_dim: Color::Rgb(96, 104, 118),
                accent_primary: Color::Rgb(20, 90, 196),
                accent_secondary: Color::Rgb(106, 40, 208),
                accent_ok: Color::Rgb(8, 112, 72),
                accent_warn: Color::Rgb(146, 78, 0),
                accent_err: Color::Rgb(182, 28, 28),
                grad_start: (20, 90, 196),
                grad_mid: (106, 40, 208),
                grad_end: (184, 24, 96),
                code_keyword: Color::Rgb(106, 40, 208),
                code_string: Color::Rgb(8, 108, 72),
                code_comment: Color::Rgb(92, 100, 116),
                code_number: Color::Rgb(146, 78, 0),
                code_type: Color::Rgb(12, 88, 152),
            },
        }
    }

    pub fn gradient_color(&self, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        let (r, g, b) = if t < 0.5 {
            lerp_rgb(self.grad_start, self.grad_mid, t * 2.0)
        } else {
            lerp_rgb(self.grad_mid, self.grad_end, (t - 0.5) * 2.0)
        };
        Color::Rgb(r, g, b)
    }

    pub fn gradient_spans(&self, text: &str, phase: f32, bold: bool) -> Vec<Span<'static>> {
        let chars: Vec<char> = text.chars().collect();
        let len = chars.len().max(1) as f32;
        chars
            .into_iter()
            .enumerate()
            .map(|(i, ch)| {
                let raw = (i as f32 / len + phase) % 1.0;
                let t = if raw < 0.5 { raw * 2.0 } else { (1.0 - raw) * 2.0 };
                let mut style = Style::default().fg(self.gradient_color(t));
                if bold {
                    style = style.add_modifier(Modifier::BOLD);
                }
                Span::styled(ch.to_string(), style)
            })
            .collect()
    }
}

fn lerp_rgb(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let ch = |x: u8, y: u8| {
        (x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    (ch(a.0, b.0), ch(a.1, b.1), ch(a.2, b.2))
}
