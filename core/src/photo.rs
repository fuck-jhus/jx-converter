use crate::{Quality, Result};
use image::{ImageDecoder, ImageReader, metadata::Orientation};
use std::io::Cursor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Jpg,
    Png,
    WebP,
}

pub struct Photo {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub icc: Option<Vec<u8>>,
    pub exif: Option<Vec<u8>>,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Los mensajes de los decodificadores están en inglés y no ayudan a quien usa el programa.
fn damaged<E>(_: E) -> String {
    "El archivo está incompleto o dañado".into()
}

pub fn is_heic(bytes: &[u8]) -> bool {
    bytes.get(4..8) == Some(b"ftyp")
}

/// Decodifica cualquier foto admitida, ya girada como debe verse.
pub fn decode(bytes: &[u8]) -> Result<Photo> {
    let mut photo = if is_heic(bytes) { decode_heic(bytes)? } else { decode_common(bytes)? };
    if let Some(exif) = &mut photo.exif {
        reset_orientation(exif);
    }
    Ok(photo)
}

fn decode_heic(bytes: &[u8]) -> Result<Photo> {
    let meta = heifer::read_metadata(bytes).map_err(damaged)?;
    let options = heifer::Options::new();
    // Con perfil ICC se conservan los colores originales y el perfil; sin él se pasa a sRGB.
    let img = if meta.icc_profile.is_some() {
        heifer::decode_rgba8(bytes, &options)
    } else {
        heifer::decode_srgb_rgba8(bytes, &options)
    }
    .map_err(damaged)?;
    Ok(Photo { width: img.width, height: img.height, rgba: img.data, icc: meta.icc_profile, exif: meta.exif })
}

/// El decodificador rellena de gris un JPG cortado; aquí se detecta porque falta la marca final.
fn is_truncated_jpg(bytes: &[u8]) -> bool {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return false;
    }
    let last = |mark: [u8; 2]| bytes.windows(2).rposition(|w| w == mark);
    match (last([0xFF, 0xDA]), last([0xFF, 0xD9])) {
        (Some(scan), Some(end)) => end < scan,
        _ => true,
    }
}

fn decode_common(bytes: &[u8]) -> Result<Photo> {
    if is_truncated_jpg(bytes) {
        return Err("El archivo está incompleto o dañado".into());
    }
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(damaged)?;
    if reader.format().is_none() {
        return Err("No es una foto en un formato admitido".into());
    }
    let mut decoder = reader.into_decoder().map_err(damaged)?;
    // Un perfil que no es RGB (gris, CMYK) ya no corresponde a los píxeles convertidos.
    let icc = decoder.icc_profile().map_err(damaged)?.filter(|p| p.get(16..20) == Some(b"RGB "));
    let exif = decoder.exif_metadata().map_err(damaged)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(decoder).map_err(damaged)?;
    img.apply_orientation(orientation);
    let rgba = img.into_rgba8();
    Ok(Photo { width: rgba.width(), height: rgba.height(), rgba: rgba.into_raw(), icc, exif })
}

/// La foto ya sale girada, así que la etiqueta EXIF 0x0112 debe quedar en 1.
fn reset_orientation(tiff: &mut [u8]) {
    let little = match tiff.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return,
    };
    let u16_at = |t: &[u8], i: usize| -> Option<u16> {
        let b = t.get(i..i.checked_add(2)?)?.try_into().ok()?;
        Some(if little { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
    };
    let Some(b) = tiff.get(4..8).and_then(|b| b.try_into().ok()) else { return };
    let ifd = if little { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } as usize;
    let Some(count) = u16_at(tiff, ifd) else { return };
    for n in 0..count as usize {
        let entry = ifd + 2 + n * 12;
        match u16_at(tiff, entry) {
            Some(0x0112) => {
                if let Some(v) = tiff.get_mut(entry + 8..entry + 10) {
                    v.copy_from_slice(&if little { 1u16.to_le_bytes() } else { 1u16.to_be_bytes() });
                }
                return;
            }
            Some(_) => {}
            None => return,
        }
    }
}

pub fn encode(photo: &Photo, format: Format, quality: Quality) -> Result<Vec<u8>> {
    match format {
        Format::Jpg => encode_jpg(photo, quality),
        Format::Png => encode_png(photo),
        #[cfg(not(target_arch = "wasm32"))]
        Format::WebP => encode_webp(photo, quality),
        #[cfg(target_arch = "wasm32")]
        Format::WebP => Err("En la web, WebP lo codifica el navegador".into()),
    }
}

/// Miniatura JPG de hasta `max` píxeles por lado. En HEIC usa la incluida en el archivo si existe.
pub fn thumbnail(bytes: &[u8], max: u32) -> Result<Vec<u8>> {
    let embedded = if is_heic(bytes) {
        heifer::decode_thumbnail_srgb_rgba8(bytes, &heifer::Options::new()).ok().flatten()
    } else {
        None
    };
    let mut p = match embedded {
        Some(t) => Photo { width: t.width, height: t.height, rgba: t.data, icc: None, exif: None },
        None => decode(bytes)?,
    };
    p.exif = None;
    if p.width.max(p.height) > max {
        let img = image::RgbaImage::from_raw(p.width, p.height, p.rgba).ok_or("Imagen incompleta")?;
        let small = image::DynamicImage::ImageRgba8(img).thumbnail(max, max).into_rgba8();
        (p.width, p.height) = small.dimensions();
        p.rgba = small.into_raw();
    }
    encode(&p, Format::Jpg, Quality::Medium)
}

pub fn convert(bytes: &[u8], format: Format, quality: Quality) -> Result<Vec<u8>> {
    encode(&decode(bytes)?, format, quality)
}

fn encode_jpg(p: &Photo, quality: Quality) -> Result<Vec<u8>> {
    use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
    let (w, h) = match (u16::try_from(p.width), u16::try_from(p.height)) {
        (Ok(w), Ok(h)) => (w, h),
        _ => return Err("JPG no admite más de 65535 píxeles por lado".into()),
    };
    let (q, sampling) = match quality {
        Quality::High => (92, SamplingFactor::F_1_1),
        Quality::Medium => (82, SamplingFactor::F_2_2),
        Quality::Light => (68, SamplingFactor::F_2_2),
    };
    // JPG no tiene transparencia: se mezcla con blanco.
    let mut rgb = Vec::with_capacity(p.rgba.len() / 4 * 3);
    for px in p.rgba.chunks_exact(4) {
        let a = px[3] as u32;
        if a == 255 {
            rgb.extend_from_slice(&px[..3]);
        } else {
            rgb.extend(px[..3].iter().map(|&c| ((c as u32 * a + 255 * (255 - a) + 127) / 255) as u8));
        }
    }
    let mut out = Vec::new();
    let mut enc = Encoder::new(&mut out, q);
    enc.set_sampling_factor(sampling);
    if let Some(exif) = p.exif.as_ref().filter(|e| e.len() < 65_000) {
        enc.add_exif_metadata(exif).map_err(err)?;
    }
    if let Some(icc) = &p.icc {
        enc.add_icc_profile(icc).map_err(err)?;
    }
    enc.encode(&rgb, w, h, ColorType::Rgb).map_err(err)?;
    Ok(out)
}

fn encode_png(p: &Photo) -> Result<Vec<u8>> {
    use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
    let mut out = Vec::new();
    let mut enc = PngEncoder::new(&mut out);
    if let Some(icc) = &p.icc {
        let _ = enc.set_icc_profile(icc.clone());
    }
    if let Some(exif) = &p.exif {
        let _ = enc.set_exif_metadata(exif.clone());
    }
    if p.rgba.chunks_exact(4).all(|px| px[3] == 255) {
        let rgb: Vec<u8> = p.rgba.chunks_exact(4).flat_map(|px| [px[0], px[1], px[2]]).collect();
        enc.write_image(&rgb, p.width, p.height, ExtendedColorType::Rgb8).map_err(err)?;
    } else {
        enc.write_image(&p.rgba, p.width, p.height, ExtendedColorType::Rgba8).map_err(err)?;
    }
    Ok(out)
}

#[cfg(not(target_arch = "wasm32"))]
fn encode_webp(p: &Photo, quality: Quality) -> Result<Vec<u8>> {
    if p.width > 16383 || p.height > 16383 {
        return Err("WebP no admite más de 16383 píxeles por lado".into());
    }
    let q = match quality {
        Quality::High => 90.0,
        Quality::Medium => 80.0,
        Quality::Light => 65.0,
    };
    let bytes = webp::Encoder::from_rgba(&p.rgba, p.width, p.height)
        .encode_simple(false, q)
        .map_err(|e| format!("{e:?}"))?;
    Ok(webp_with_metadata(&bytes, p))
}

/// El codificador entrega solo la imagen; el perfil de color y el EXIF van en un contenedor VP8X.
pub fn webp_with_metadata(webp: &[u8], p: &Photo) -> Vec<u8> {
    if p.icc.is_none() && p.exif.is_none() {
        return webp.to_vec();
    }
    fn chunk(out: &mut Vec<u8>, id: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(id);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
    }
    let alpha = p.rgba.chunks_exact(4).any(|px| px[3] != 255);
    let flags = (p.icc.is_some() as u8) << 5 | (alpha as u8) << 4 | (p.exif.is_some() as u8) << 3;
    let mut vp8x = vec![flags, 0, 0, 0];
    vp8x.extend_from_slice(&(p.width - 1).to_le_bytes()[..3]);
    vp8x.extend_from_slice(&(p.height - 1).to_le_bytes()[..3]);
    let mut body = b"WEBP".to_vec();
    chunk(&mut body, b"VP8X", &vp8x);
    if let Some(icc) = &p.icc {
        chunk(&mut body, b"ICCP", icc);
    }
    // Se copian solo los bloques de imagen.
    let mut i = 12;
    while let Some(head) = webp.get(i..i + 8) {
        let len = u32::from_le_bytes(head[4..8].try_into().unwrap()) as usize;
        let end = (i + 8 + len + len % 2).min(webp.len());
        if matches!(&head[..4], b"ALPH" | b"VP8 " | b"VP8L") {
            body.extend_from_slice(&webp[i..end]);
        }
        i = end;
    }
    if let Some(exif) = &p.exif {
        chunk(&mut body, b"EXIF", exif);
    }
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Photo {
        // 3x2, primer píxel transparente; EXIF mínimo con orientación 6.
        let mut rgba = vec![200u8; 24];
        rgba.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        rgba[..4].copy_from_slice(&[0, 0, 0, 0]);
        let exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0".to_vec();
        Photo { width: 3, height: 2, rgba, icc: None, exif: Some(exif) }
    }

    #[test]
    fn rotates_and_resets_orientation() {
        for f in [Format::Jpg, Format::Png, Format::WebP] {
            let p = decode(&encode(&sample(), f, Quality::High).unwrap()).unwrap();
            assert_eq!((p.width, p.height), (2, 3), "{f:?}");
            assert_eq!(p.exif.unwrap()[18], 1, "{f:?}");
        }
    }

    #[test]
    fn transparency_becomes_white_only_in_jpg() {
        let mut s = sample();
        s.exif = None;
        s.rgba.chunks_exact_mut(4).for_each(|p| p.fill(0));
        let jpg = decode(&encode(&s, Format::Jpg, Quality::High).unwrap()).unwrap();
        assert_eq!(&jpg.rgba[..4], [255; 4]);
        assert_eq!(decode(&encode(&s, Format::WebP, Quality::High).unwrap()).unwrap().rgba[3], 0);
    }

    #[test]
    fn rejects_damaged_files() {
        let jpg = encode(&sample(), Format::Jpg, Quality::High).unwrap();
        assert!(decode(&jpg[..jpg.len() - 4]).is_err());
        assert!(decode(b"hola").is_err());
        assert!(decode(b"\0\0\0\x18ftypheic").is_err());
        assert!(decode(b"").is_err());
    }
}
