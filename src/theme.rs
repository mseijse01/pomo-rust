//! Pastel palette shared by the timer screen and `pomo stats`.
//!
//! Colours come from the 256-colour palette, which Windows Terminal, macOS
//! Terminal and most others support, so no terminal detection is needed.

use ratatui::style::Color;

/// One palette entry, usable by ratatui and as a raw ANSI code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shade(u8);

impl Shade {
    pub fn color(self) -> Color {
        Color::Indexed(self.0)
    }

    /// SGR parameters for plain ANSI output, e.g. "38;5;210".
    pub fn ansi(self) -> String {
        format!("38;5;{}", self.0)
    }
}

/// Soft coral
pub const WORK: Shade = Shade(210);
/// Mint
pub const SHORT_BREAK: Shade = Shade(151);
/// Sky blue
pub const LONG_BREAK: Shade = Shade(153);
/// Butter yellow
pub const PAUSED: Shade = Shade(222);
/// Light grey for secondary text
pub const MUTED: Shade = Shade(246);
/// Darker grey for hints, borders and empty bar cells
pub const FAINT: Shade = Shade(240);
/// Lavender for task names
pub const TASK: Shade = Shade(183);
