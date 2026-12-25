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
                bg: Color::Rgb(11, 13, 20),
                surface: Color::Rgb(20, 24, 36),
                surface_alt: Color::Rgb(28, 33, 49),
                code_bg: Color::Rgb(17, 21, 32),
                code_header_bg: Color::Rgb(24, 29, 43),
                border: Color::Rgb(42, 49, 68),
                border_focus: Color::Rgb(106, 133, 255),
                fg: Color::Rgb(230, 237, 247),
                fg_muted: Color::Rgb(148, 160, 184),
                fg_dim: Color::Rgb(92, 103, 128),
                accent_primary: Color::Rgb(110, 155, 255),
                accent_secondary: Color::Rgb(180, 130, 255),
                accent_ok: Color::Rgb(52, 211, 153),
                accent_warn: Color::Rgb(251, 191, 36),
                accent_err: Color::Rgb(251, 113, 133),
                grad_start: (66, 133, 244),  // Google Blue
                grad_mid: (147, 101, 255),   // Gemini Indigo-Violet
                grad_end: (255, 107, 138),   // Gemini Rose
                code_keyword: Color::Rgb(192, 132, 252),
                code_string: Color::Rgb(110, 231, 183),
                code_comment: Color::Rgb(100, 116, 139),
                code_number: Color::Rgb(251, 191, 36),
                code_type: Color::Rgb(125, 211, 252),
            },
            ThemeKind::Aurora => Self {
                kind,
                bg: Color::Rgb(9, 15, 22),
                surface: Color::Rgb(15, 25, 36),
                surface_alt: Color::Rgb(22, 36, 52),
                code_bg: Color::Rgb(12, 21, 31),
                code_header_bg: Color::Rgb(19, 32, 46),
                border: Color::Rgb(36, 58, 76),
                border_focus: Color::Rgb(56, 189, 248),
                fg: Color::Rgb(226, 240, 248),
                fg_muted: Color::Rgb(138, 166, 184),
                fg_dim: Color::Rgb(84, 110, 128),
                accent_primary: Color::Rgb(56, 189, 248),
                accent_secondary: Color::Rgb(129, 140, 248),
                accent_ok: Color::Rgb(45, 212, 191),
                accent_warn: Color::Rgb(251, 191, 36),
                accent_err: Color::Rgb(248, 113, 113),
                grad_start: (45, 212, 191),
                grad_mid: (56, 189, 248),
                grad_end: (167, 139, 250),
                code_keyword: Color::Rgb(129, 140, 248),
                code_string: Color::Rgb(94, 234, 212),
                code_comment: Color::Rgb(96, 125, 145),
                code_number: Color::Rgb(253, 186, 116),
                code_type: Color::Rgb(125, 211, 252),
            },
            ThemeKind::Midnight => Self {
                kind,
                bg: Color::Rgb(0, 0, 0),
                surface: Color::Rgb(14, 14, 18),
                surface_alt: Color::Rgb(24, 24, 32),
                code_bg: Color::Rgb(10, 10, 14),
                code_header_bg: Color::Rgb(20, 20, 28),
                border: Color::Rgb(38, 38, 52),
                border_focus: Color::Rgb(139, 92, 246),
                fg: Color::Rgb(240, 242, 248),
                fg_muted: Color::Rgb(148, 152, 170),
                fg_dim: Color::Rgb(88, 92, 110),
                accent_primary: Color::Rgb(96, 165, 250),
                accent_secondary: Color::Rgb(192, 132, 252),
                accent_ok: Color::Rgb(52, 211, 153),
                accent_warn: Color::Rgb(251, 191, 36),
                accent_err: Color::Rgb(251, 113, 133),
                grad_start: (66, 133, 244),
                grad_mid: (168, 85, 247),
                grad_end: (244, 114, 182),
                code_keyword: Color::Rgb(192, 132, 252),
                code_string: Color::Rgb(134, 239, 172),
                code_comment: Color::Rgb(100, 105, 120),
                code_number: Color::Rgb(252, 211, 77),
                code_type: Color::Rgb(147, 197, 253),
            },
            ThemeKind::Light => Self {
                kind,
                bg: Color::Rgb(255, 255, 255),
                surface: Color::Rgb(240, 244, 249),
                surface_alt: Color::Rgb(226, 232, 240),
                code_bg: Color::Rgb(244, 246, 250),
                code_header_bg: Color::Rgb(230, 235, 244),
                border: Color::Rgb(203, 213, 225),
                border_focus: Color::Rgb(26, 115, 232),
                fg: Color::Rgb(31, 31, 31),
                fg_muted: Color::Rgb(95, 99, 104),
                fg_dim: Color::Rgb(138, 143, 152),
                accent_primary: Color::Rgb(26, 115, 232),
                accent_secondary: Color::Rgb(124, 58, 237),
                accent_ok: Color::Rgb(5, 150, 105),
                accent_warn: Color::Rgb(217, 119, 6),
                accent_err: Color::Rgb(220, 38, 38),
                grad_start: (26, 115, 232),
                grad_mid: (124, 58, 237),
                grad_end: (219, 39, 119),
                code_keyword: Color::Rgb(124, 58, 237),
                code_string: Color::Rgb(5, 122, 85),
                code_comment: Color::Rgb(107, 114, 128),
                code_number: Color::Rgb(180, 83, 9),
                code_type: Color::Rgb(3, 105, 161),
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
                // Ping-pong so animated gradients flow smoothly without harsh seams.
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
    let ch = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    (ch(a.0, b.0), ch(a.1, b.1), ch(a.2, b.2))
}
