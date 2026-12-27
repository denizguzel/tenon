//! What file previews need besides drawing: reading sizes and frames of pictures,
//! comparing them, and the other formats the diff panes show in their own way. GPUI-free,
//! so it is tested on every platform.

pub(crate) mod aseprite;
pub(crate) mod binary;
pub(crate) mod data;
pub(crate) mod git_file;
pub(crate) mod html;
pub(crate) mod image;
pub(crate) mod lockfile;
pub(crate) mod markdown;
pub(crate) mod media;
pub(crate) mod notebook;
pub(crate) mod spritesheet;
pub(crate) mod table;
