use ratatui::style::Color;

/// Catppuccin Mocha palette
#[allow(dead_code)]
pub const BASE: Color = Color::Rgb(30, 30, 46);        // #1e1e2e — main bg
pub const MANTLE: Color = Color::Rgb(24, 24, 37);      // #181825 — sidebar bg
pub const SURFACE0: Color = Color::Rgb(49, 50, 68);    // #313244 — title bars, selection
pub const SURFACE1: Color = Color::Rgb(69, 71, 90);    // #45475a — secondary surfaces
pub const OVERLAY0: Color = Color::Rgb(108, 112, 134); // #6c7086 — muted text, separators
pub const TEXT: Color = Color::Rgb(205, 214, 244);     // #cdd6f4 — main text
pub const SUBTEXT: Color = Color::Rgb(166, 173, 200);  // #a6adc8 — dimmed text
pub const BLUE: Color = Color::Rgb(137, 180, 250);     // #89b4fa — accent / table names
pub const GREEN: Color = Color::Rgb(166, 227, 161);    // #a6e3a1 — success / pg-aura pill
pub const TEAL: Color = Color::Rgb(148, 226, 213);     // #94e2d5 — views
pub const YELLOW: Color = Color::Rgb(249, 226, 175);   // #f9e2af — filters / warnings
pub const RED: Color = Color::Rgb(243, 139, 168);      // #f38ba8 — errors
pub const MAUVE: Color = Color::Rgb(203, 166, 247);    // #cba6f7 — schemas
pub const PEACH: Color = Color::Rgb(250, 179, 135);    // #fab387 — edit / pk indicator
