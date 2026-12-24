//! Motor de JX Converter: fotos en memoria (sirve también en WebAssembly) y videos con FFmpeg.
pub mod photo;
#[cfg(not(target_arch = "wasm32"))]
pub mod files;
#[cfg(not(target_arch = "wasm32"))]
pub mod video;
#[cfg(target_arch = "wasm32")]
mod wasm;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    High,
    Medium,
    Light,
}

pub type Result<T> = std::result::Result<T, String>;
