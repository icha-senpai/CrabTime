//! Shared GPUI writing surface. The host owns the toolbar layout, storage,
//! permissions, and publication; these types don't connect to a database.
mod buffer;
pub mod field;
mod flow;

pub use buffer::{BlockEdit, BlockInsert, Buffer, ColorTarget, Mark, TextMap, document_chars};
pub use crabtime_domain::blog as document;
pub use field::{Field, bind_keys};

/// Colors that the surface uses for editor chrome, in `0xRRGGBB` form.
#[derive(Clone, Copy)]
pub struct Palette {
    pub surface: u32,
    pub border: u32,
    pub muted: u32,
    pub accent: u32,
    pub link: u32,
    pub warning: u32,
    pub overlay: u32,
    pub selection: u32,
    pub code: u32,
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            surface: 0x140c20,
            border: 0x513153,
            muted: 0xd2b8d0,
            accent: 0xff78b0,
            link: 0xa5f4d9,
            warning: 0xffbb8b,
            overlay: 0x100917,
            selection: 0x6e315c,
            code: 0x271a36,
        }
    }
}
