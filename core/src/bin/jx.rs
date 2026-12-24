//! Prueba del motor: jx <jpg|png|webp|mp4|mov|mkv|webm|gif|mp3|m4a|wav> <alta|media|ligera> <carpeta de salida> <archivos...>
use jx_core::{Quality, files, files::Target, photo::Format, video};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [fmt, quality, dir, files @ ..] = args.as_slice() else {
        eprintln!("uso: jx <jpg|png|webp|mp4|mov|mkv|webm|gif|mp3|m4a|wav> <alta|media|ligera> <salida> <archivos...>");
        std::process::exit(2);
    };
    let videos_to = Target::Video(match fmt.as_str() {
        "mov" => video::Format::Mov,
        "mkv" => video::Format::Mkv,
        "webm" => video::Format::WebM,
        "gif" => video::Format::Gif,
        "mp3" => video::Format::Mp3,
        "m4a" => video::Format::M4a,
        "wav" => video::Format::Wav,
        _ => video::Format::Mp4,
    });
    let fmt = match fmt.as_str() {
        "jpg" => Format::Jpg,
        "mp4" | "mov" | "mkv" | "webm" | "gif" | "mp3" | "m4a" | "wav" => Format::Jpg,
        "png" => Format::Png,
        "webp" => Format::WebP,
        _ => {
            eprintln!("formato desconocido: {fmt}");
            std::process::exit(2);
        }
    };
    let q = match quality.as_str() {
        "media" => Quality::Medium,
        "ligera" => Quality::Light,
        _ => Quality::High,
    };
    let dir = PathBuf::from(dir);
    let ffmpeg = PathBuf::from(std::env::var("JX_FFMPEG").unwrap_or_else(|_| "ffmpeg".into()));
    let (videos, photos): (Vec<PathBuf>, Vec<PathBuf>) =
        files.iter().map(PathBuf::from).partition(|p| files::is_video(p));
    let failed = AtomicUsize::new(0);
    let print = Mutex::new(());
    let one = |f: &Path| {
        let t = Instant::now();
        let r = files::convert(f, &dir, if files::is_video(f) { videos_to } else { Target::Photo(fmt) }, q, &ffmpeg, |_| true);
        let _g = print.lock();
        match r {
            Ok(d) => {
                println!("ok    {} -> {} ({} ms)", f.display(), d.path.display(), t.elapsed().as_millis());
                if let Some(w) = d.warning {
                    println!("      {w}");
                }
            }
            Err(e) => {
                failed.fetch_add(1, Ordering::Relaxed);
                println!("error {}: {e}", f.display());
            }
        }
    };
    // Fotos en paralelo; videos de uno en uno, porque FFmpeg ya usa todos los núcleos.
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).min(photos.len().max(1));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| while let Some(f) = photos.get(next.fetch_add(1, Ordering::Relaxed)) { one(f) });
        }
    });
    videos.iter().for_each(|f| one(f));
    if failed.into_inner() > 0 {
        std::process::exit(1);
    }
}
