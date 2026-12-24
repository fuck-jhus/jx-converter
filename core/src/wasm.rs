//! Interfaz mínima para el navegador, sin generadores: el trabajador copia bytes y lee el resultado.
use crate::{Quality, photo};
use image::codecs::gif::{GifEncoder, Repeat};
use std::cell::RefCell;

/// Escribe el GIF directamente en `OUT`.
struct Sink;
impl std::io::Write for Sink {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        OUT.with(|o| o.borrow_mut().extend_from_slice(b));
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

thread_local! {
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static GIF: RefCell<Option<GifEncoder<Sink>>> = const { RefCell::new(None) };
    static PHOTO: RefCell<Option<photo::Photo>> = const { RefCell::new(None) };
}

/// Guarda el resultado y devuelve 0 si salió bien o 1 si `OUT` contiene un mensaje de error.
fn finish(r: crate::Result<Vec<u8>>) -> u32 {
    let (bytes, code) = match r {
        Ok(b) => (b, 0),
        Err(e) => (e.into_bytes(), 1),
    };
    OUT.with(|o| *o.borrow_mut() = bytes);
    code
}

fn quality(q: u32) -> Quality {
    [Quality::High, Quality::Medium, Quality::Light][q.min(2) as usize]
}

/// # Safety
/// `ptr` y `len` deben venir de `alloc`; el búfer se libera aquí.
unsafe fn take(ptr: *mut u8, len: usize) -> Vec<u8> {
    unsafe { Vec::from_raw_parts(ptr, len, len) }
}

#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}

#[unsafe(no_mangle)]
pub extern "C" fn out_ptr() -> *const u8 {
    OUT.with(|o| o.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn out_len() -> usize {
    OUT.with(|o| o.borrow().len())
}

/// `format`: 0 JPG, 1 PNG.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn convert(ptr: *mut u8, len: usize, format: u32, q: u32) -> u32 {
    let bytes = unsafe { take(ptr, len) };
    let format = if format == 0 { photo::Format::Jpg } else { photo::Format::Png };
    finish(photo::convert(&bytes, format, quality(q)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn thumbnail(ptr: *mut u8, len: usize, max: u32) -> u32 {
    let bytes = unsafe { take(ptr, len) };
    finish(photo::thumbnail(&bytes, max))
}

/// Deja los píxeles en `OUT` (ancho, alto y RGBA) para que el navegador codifique WebP.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn webp_begin(ptr: *mut u8, len: usize) -> u32 {
    let bytes = unsafe { take(ptr, len) };
    finish(photo::decode(&bytes).map(|p| {
        let mut out = Vec::with_capacity(p.rgba.len() + 8);
        out.extend_from_slice(&p.width.to_le_bytes());
        out.extend_from_slice(&p.height.to_le_bytes());
        out.extend_from_slice(&p.rgba);
        PHOTO.with(|slot| *slot.borrow_mut() = Some(p));
        out
    }))
}

/// Añade a un WebP del navegador el perfil de color y el EXIF de la foto original.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn webp_end(ptr: *mut u8, len: usize) -> u32 {
    let webp = unsafe { take(ptr, len) };
    let p = PHOTO.with(|slot| slot.borrow_mut().take());
    finish(p.map(|p| photo::webp_with_metadata(&webp, &p)).ok_or_else(|| "Sin foto".into()))
}

#[unsafe(no_mangle)]
pub extern "C" fn gif_begin() -> u32 {
    OUT.with(|o| o.borrow_mut().clear());
    let mut gif = GifEncoder::new_with_speed(Sink, 10);
    let r = gif.set_repeat(Repeat::Infinite);
    GIF.with(|g| *g.borrow_mut() = Some(gif));
    r.is_err() as u32
}

/// Añade un cuadro RGBA que dura `ms` milisegundos. Devuelve 0 si salió bien.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gif_frame(ptr: *mut u8, len: usize, width: u32, height: u32, ms: u32) -> u32 {
    let rgba = unsafe { take(ptr, len) };
    let frame = image::RgbaImage::from_raw(width, height, rgba)
        .map(|b| image::Frame::from_parts(b, 0, 0, image::Delay::from_numer_denom_ms(ms, 1)));
    let ok = GIF.with(|g| Some(g.borrow_mut().as_mut()?.encode_frame(frame?).is_ok()));
    (ok != Some(true)) as u32
}

/// Cierra el GIF: el archivo completo queda en `OUT`.
#[unsafe(no_mangle)]
pub extern "C" fn gif_end() {
    GIF.with(|g| g.borrow_mut().take());
}
