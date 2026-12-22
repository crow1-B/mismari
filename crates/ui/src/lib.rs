//! Look and layout of everything on screen, rendered to pixel buffers.
//! No OS code here: the Windows layer only blits the results, so the whole
//! design can be changed (or previewed as PNG) without touching it.

pub mod bar;
pub mod bubble;
pub mod draw;
pub mod fonts;
pub mod forged;
pub mod icon;
pub mod panel;
pub mod pixel;
pub mod theme;

pub use bar::{BarLayout, Hit};
pub use draw::{to_bgra, RectF};
pub use fonts::Fonts;
pub use theme::{Rgba, Theme};
pub use tiny_skia::Pixmap;
