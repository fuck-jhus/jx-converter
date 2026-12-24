#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use jx_core::{Quality, files, files::Target, photo, video};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{Manager, State, ipc::Channel};
use tauri_plugin_opener::OpenerExt;

struct App {
    ffmpeg: PathBuf,
    cancel: AtomicBool,
}

#[derive(serde::Serialize)]
struct Converted {
    name: String,
    path: PathBuf,
    warn: Option<String>,
}

/// El instalador deja ffmpeg junto al programa; en desarrollo se usa el del sistema.
fn find_ffmpeg() -> PathBuf {
    let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(name)))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| name.into())
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

/// Los primeros bytes, para reconocer el formato, y el tamaño, para calcular el progreso total.
#[tauri::command]
async fn head(path: PathBuf) -> Result<(Vec<u8>, u64), String> {
    blocking(move || {
        use std::io::Read;
        let mut bytes = Vec::with_capacity(64);
        let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
        let size = file.metadata().map_err(|e| e.to_string())?.len();
        file.take(64).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        Ok((bytes, size))
    })
    .await
}

#[tauri::command]
async fn thumb(app: tauri::AppHandle, path: PathBuf, video: bool) -> Result<tauri::ipc::Response, String> {
    blocking(move || {
        let jpg = if video {
            video::thumbnail(&app.state::<App>().ffmpeg, &path, 420)?
        } else {
            photo::thumbnail(&std::fs::read(&path).map_err(|e| e.to_string())?, 420)?
        };
        Ok(tauri::ipc::Response::new(jpg))
    })
    .await
}

#[tauri::command]
async fn convert(
    app: tauri::AppHandle,
    path: PathBuf,
    folder: Option<PathBuf>,
    format: String,
    quality: u8,
    progress: Channel<f64>,
) -> Result<Converted, String> {
    blocking(move || {
        let state = app.state::<App>();
        let target = match format.as_str() {
            "PNG" => Target::Photo(photo::Format::Png),
            "WebP" => Target::Photo(photo::Format::WebP),
            "MP4" => Target::Video(video::Format::Mp4),
            "MOV" => Target::Video(video::Format::Mov),
            "MKV" => Target::Video(video::Format::Mkv),
            "WebM" => Target::Video(video::Format::WebM),
            "GIF" => Target::Video(video::Format::Gif),
            "MP3" => Target::Video(video::Format::Mp3),
            "M4A" => Target::Video(video::Format::M4a),
            "WAV" => Target::Video(video::Format::Wav),
            _ => Target::Photo(photo::Format::Jpg),
        };
        let quality = [Quality::High, Quality::Medium, Quality::Light][quality.min(2) as usize];
        let dir = folder.unwrap_or_else(|| path.parent().unwrap_or(Path::new(".")).join("Convertidos"));
        let done = files::convert(&path, &dir, target, quality, &state.ffmpeg, |p| {
            let _ = progress.send(p);
            !state.cancel.load(Ordering::Relaxed)
        })?;
        Ok(Converted {
            name: done.path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            path: done.path,
            warn: done.warning,
        })
    })
    .await
}

/// Se llama con `false` al empezar una tanda y con `true` al cancelarla.
#[tauri::command]
fn set_cancel(state: State<App>, cancel: bool) {
    state.cancel.store(cancel, Ordering::Relaxed);
}

/// Archivos soltados sobre el icono del programa o abiertos con «Abrir con».
#[tauri::command]
fn initial_files() -> Vec<PathBuf> {
    std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .filter_map(|p| std::path::absolute(p).ok())
        .collect()
}

/// Abre el Explorador con los archivos convertidos ya seleccionados.
#[tauri::command]
fn reveal(app: tauri::AppHandle, paths: Vec<PathBuf>) -> Result<(), String> {
    app.opener().reveal_items_in_dir(paths).map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(App { ffmpeg: find_ffmpeg(), cancel: AtomicBool::new(false) })
        .invoke_handler(tauri::generate_handler![head, thumb, convert, set_cancel, reveal, initial_files])
        .run(tauri::generate_context!())
        .expect("no se pudo abrir la ventana");
}
