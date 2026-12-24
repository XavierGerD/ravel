//! What the editor's windows share, whatever system draws them and whatever DAW they're in: the
//! pages' drawing as the core sends it (format), the view over them (geometry), lines and glyphs put
//! on pixels (pixel), and the mouse and keys gathered for the core (input).
pub mod format;
pub mod geometry;
pub mod input;
pub mod pixel;
