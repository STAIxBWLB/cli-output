//! CLI Output Standard v1.
//!
//! Grapheme segmentation supports the standard terminal clusters, including
//! Hangul, emoji sequences and flags. Indic conjunct joining is currently omitted.
//! Private-use characters use the default Unicode grapheme break class.

mod color;
mod report;
mod spans;
mod text;
mod tokens;
mod width;

pub use color::*;
pub use report::*;
pub use spans::*;
pub use text::*;
pub use tokens::*;
pub use width::cell_width;

pub struct ExitCodes {
    pub ok: i32,
    pub fail: i32,
    pub usage: i32,
    pub tempfail: i32,
}

pub const EXIT: ExitCodes = ExitCodes {
    ok: 0,
    fail: 1,
    usage: 2,
    tempfail: 75,
};
