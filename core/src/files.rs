//! Conversión de archivos en disco. Nunca toca el original ni pisa otro archivo.
use crate::{Quality, Result, photo, video};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Photo(photo::Format),
    Mp4,
    Mp3,
}

impl Target {
    fn ext(self) -> &'static str {
        match self {
            Target::Photo(photo::Format::Jpg) => "jpg",
            Target::Photo(photo::Format::Png) => "png",
            Target::Photo(photo::Format::WebP) => "webp",
            Target::Mp4 => "mp4",
            Target::Mp3 => "mp3",
        }
    }
}

pub struct Done {
    pub path: PathBuf,
    pub warning: Option<String>,
}

pub fn is_video(p: &Path) -> bool {
    let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    ["mov", "mkv", "avi", "webm", "mp4", "m4v"].contains(&ext.as_str())
}

/// Reserva un nombre libre creando el archivo: foto.jpg, foto (1).jpg...
fn reserve(dir: &Path, stem: &str, ext: &str) -> Result<PathBuf> {
    for n in 0..10_000 {
        let name = if n == 0 { format!("{stem}.{ext}") } else { format!("{stem} ({n}).{ext}") };
        let path = dir.join(name);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("No se puede escribir en {}: {e}", dir.display())),
        }
    }
    Err("Demasiados archivos con el mismo nombre".into())
}

/// `progress` recibe valores de 0 a 1 y devuelve `false` para cancelar.
pub fn convert(
    input: &Path,
    dir: &Path,
    target: Target,
    quality: Quality,
    ffmpeg: &Path,
    progress: impl FnMut(f64) -> bool,
) -> Result<Done> {
    if !input.is_file() {
        return Err("El archivo ya no está en su lugar".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("No se puede crear {}: {e}", dir.display()))?;
    let path = reserve(dir, &input.file_stem().unwrap_or_default().to_string_lossy(), target.ext())?;
    let work = || -> Result<Option<String>> {
        match target {
            Target::Mp4 => {
                let plan = video::to_mp4(ffmpeg, input, &path, quality, progress)?;
                Ok((plan.dropped_subtitles > 0).then(|| "Se omitieron los subtítulos en imagen".into()))
            }
            Target::Mp3 => video::to_mp3(ffmpeg, input, &path, quality, progress).map(|()| None),
            Target::Photo(format) => {
                let bytes = std::fs::read(input).map_err(|e| e.to_string())?;
                std::fs::write(&path, photo::convert(&bytes, format, quality)?).map_err(|e| e.to_string())?;
                Ok(None)
            }
        }
    };
    match work() {
        Ok(warning) => Ok(Done { path, warning }),
        Err(e) => {
            // No se dejan archivos a medias.
            let _ = std::fs::remove_file(&path);
            Err(e)
        }
    }
}
