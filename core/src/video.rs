use crate::{Quality, Result};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Mp4,
    Mov,
    Mkv,
    WebM,
    Gif,
    Mp3,
    M4a,
    Wav,
}

/// Lo que hay dentro de un archivo, según la descripción que FFmpeg imprime con `-i`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tracks {
    /// Códec del video y si está en 4:2:0 de 8 bits, lo que cualquier reproductor admite.
    pub video: Option<(String, bool)>,
    pub hdr: bool,
    /// Códec de cada pista de audio.
    pub audio: Vec<String>,
    /// Códec de cada pista de subtítulos.
    pub subtitles: Vec<String>,
    /// El contenedor no guarda bien el orden de los cuadros: copiarlos daría un video a saltos.
    pub loose_times: bool,
}

pub fn tracks(info: &str) -> Tracks {
    let mut t = Tracks::default();
    for line in info.lines().map(str::trim) {
        if let Some(input) = line.strip_prefix("Input #0, ") {
            t.loose_times = ["avi", "mpeg,", "asf", "mpegvideo"].iter().any(|k| input.starts_with(k));
        }
        if !line.starts_with("Stream #0") {
            continue;
        }
        let after = |kind: &str| line.split_once(kind).map(|(_, r)| r);
        let codec = |r: &str| r.split([' ', ',']).next().unwrap_or_default().to_string();
        if let Some(v) = after(" Video: ") {
            if t.video.is_none() && !line.contains("(attached pic)") {
                let common = v.contains("yuv420p(") || v.contains("yuv420p,") || v.contains("yuvj420p");
                t.hdr = v.contains("smpte2084") || v.contains("arib-std-b67");
                t.video = Some((codec(v), common));
            }
        } else if let Some(a) = after(" Audio: ") {
            t.audio.push(codec(a));
        } else if let Some(s) = after(" Subtitle: ") {
            t.subtitles.push(codec(s));
        }
    }
    t
}

/// ¿Puede copiarse el video sin volver a comprimirlo?
fn keeps_video(format: Format, t: &Tracks) -> bool {
    let Some((codec, common)) = &t.video else { return false };
    let is = |list: &[&str]| list.contains(&codec.as_str());
    match format {
        _ if t.loose_times => false,
        Format::Mp4 | Format::Mov => is(&["h264"]) && *common,
        // MKV admite casi todo, así que se conserva la calidad original.
        Format::Mkv => is(&["h264", "hevc", "vp8", "vp9", "av1", "mpeg4", "mpeg2video", "prores", "ffv1"]),
        Format::WebM => is(&["vp8", "vp9", "av1"]),
        _ => false,
    }
}

/// Argumentos para una pista de audio: copiarla o el códec con su tasa.
fn audio_codec(format: Format, codec: &str, quality: Quality) -> (&'static str, Option<&'static str>) {
    let is = |list: &[&str]| list.contains(&codec);
    let step = |rates: [&'static str; 3]| Some(rates[quality as usize]);
    match format {
        Format::Mp4 | Format::Mov if is(&["aac", "mp3"]) => ("copy", None),
        Format::Mkv if is(&["aac", "mp3", "ac3", "eac3", "dts", "truehd", "opus", "vorbis", "flac"]) => ("copy", None),
        Format::WebM if is(&["opus", "vorbis"]) => ("copy", None),
        Format::Mp3 if is(&["mp3"]) => ("copy", None),
        Format::M4a if is(&["aac"]) => ("copy", None),
        Format::WebM => ("libopus", step(["160k", "128k", "96k"])),
        Format::Mp3 => ("libmp3lame", step(["256k", "192k", "128k"])),
        Format::M4a => ("aac", step(["256k", "192k", "128k"])),
        Format::Wav => ("pcm_s16le", None),
        _ => ("aac", Some("192k")),
    }
}

fn command(ffmpeg: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // sin ventana de consola
    }
    c.stdin(Stdio::null());
    c
}

/// Duración en microsegundos, de la línea `Duration: 00:01:02.50` de FFmpeg.
fn duration(info: &str) -> Option<f64> {
    let t = info.split_once("Duration: ")?.1.split(',').next()?.trim();
    let mut secs = 0.0;
    for part in t.split(':') {
        secs = secs * 60.0 + part.parse::<f64>().ok()?;
    }
    (secs > 0.0).then_some(secs * 1e6)
}

fn probe(ffmpeg: &Path, input: &Path) -> Result<String> {
    let out = command(ffmpeg)
        .args(["-hide_banner", "-i"])
        .arg(input)
        .output()
        .map_err(|e| format!("No se pudo abrir FFmpeg: {e}"))?;
    Ok(String::from_utf8_lossy(&out.stderr).into_owned())
}

/// Convierte un video a otro formato, a GIF o solo su audio. `progress` recibe valores de 0 a 1 y
/// devuelve `false` para cancelar. Devuelve cuántas pistas de subtítulos no se pudieron guardar.
pub fn convert(
    ffmpeg: &Path,
    input: &Path,
    output: &Path,
    format: Format,
    quality: Quality,
    progress: impl FnMut(f64) -> bool,
) -> Result<usize> {
    let info = probe(ffmpeg, input)?;
    let t = tracks(&info);
    let only_audio = matches!(format, Format::Mp3 | Format::M4a | Format::Wav);
    if only_audio && t.audio.is_empty() {
        return Err("Este video no tiene audio".into());
    }
    if !only_audio && t.video.is_none() {
        return Err("No se encontró video en el archivo".into());
    }
    let mut c = command(ffmpeg);
    c.args(["-hide_banner", "-v", "error", "-nostats", "-progress", "pipe:1", "-y", "-i"]).arg(input);
    c.args(["-map_metadata", "0"]);
    let mut dropped = 0;
    if !only_audio {
        c.args(["-map", "0:V:0"]);
        video_args(&mut c, format, &t, quality);
    }
    if only_audio {
        c.args(["-map", "0:a:0"]);
    } else if format != Format::Gif {
        c.args(["-map", "0:a?"]);
    }
    if format != Format::Gif {
        let count = if only_audio { 1 } else { t.audio.len() };
        for (i, codec) in t.audio.iter().take(count).enumerate() {
            let (encoder, rate) = audio_codec(format, codec, quality);
            c.args([&format!("-c:a:{i}"), encoder]);
            if let Some(rate) = rate {
                c.args([&format!("-b:a:{i}"), rate]);
            }
            if encoder == "libopus" || encoder == "libmp3lame" {
                // MP3 solo admite estéreo, y Opus no acepta todas las disposiciones envolventes.
                c.args([&format!("-ac:a:{i}"), "2"]);
            }
        }
        if !only_audio {
            dropped = subtitle_args(&mut c, format, &t);
        }
    }
    let muxer = match format {
        Format::Mp4 => "mp4",
        Format::Mov => "mov",
        Format::Mkv => "matroska",
        Format::WebM => "webm",
        Format::Gif => "gif",
        Format::Mp3 => "mp3",
        Format::M4a => "ipod",
        Format::Wav => "wav",
    };
    match format {
        Format::Mp4 | Format::Mov | Format::M4a => c.args(["-movflags", "+faststart"]),
        Format::Wav => c.args(["-rf64", "auto"]),
        _ => &mut c,
    };
    c.args(["-f", muxer]).arg(output);
    run(c, duration(&info), progress)?;
    Ok(dropped)
}

fn video_args(c: &mut Command, format: Format, t: &Tracks, quality: Quality) {
    // En calidad alta se copia sin pérdida; en las otras se busca un archivo más pequeño.
    if quality == Quality::High && keeps_video(format, t) {
        c.args(["-c:v", "copy"]);
        return;
    }
    let mut filter = String::new();
    if t.hdr {
        filter += "zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv,";
    }
    if format == Format::Gif {
        let (fps, side) = [(15, 640), (12, 480), (10, 320)][quality as usize];
        // Una paleta por cuadro evita guardar todo el video en memoria.
        filter += &format!(
            "fps={fps},scale='min({side},iw)':'min({side},ih)':force_original_aspect_ratio=decrease:flags=lanczos,\
             split[a][b];[a]palettegen=stats_mode=single[p];[b][p]paletteuse=new=1:dither=bayer:bayer_scale=4"
        );
        c.args(["-vf", &filter, "-loop", "0"]);
        return;
    }
    // En 4:2:0 los lados deben ser pares.
    filter += "scale=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p";
    c.args(["-vf", &filter]);
    if format == Format::WebM {
        let crf = ["24", "31", "38"][quality as usize];
        c.args(["-c:v", "libvpx-vp9", "-crf", crf, "-b:v", "0"]);
        c.args(["-deadline", "realtime", "-cpu-used", "6", "-row-mt", "1", "-tile-columns", "2", "-g", "240"]);
    } else {
        c.args(["-c:v", "libx264", "-preset", "veryfast", "-crf", ["18", "23", "28"][quality as usize]]);
    }
}

/// Los subtítulos de texto se guardan en el formato de cada contenedor; los de imagen solo caben en MKV.
fn subtitle_args(c: &mut Command, format: Format, t: &Tracks) -> usize {
    let (mut kept, mut dropped) = (0, 0);
    for (i, codec) in t.subtitles.iter().enumerate() {
        let text = ["subrip", "ass", "ssa", "mov_text", "webvtt", "text"].contains(&codec.as_str());
        let encoder = match format {
            Format::Mp4 | Format::Mov if text => "mov_text",
            Format::WebM if text => "webvtt",
            Format::Mkv if codec == "mov_text" => "subrip",
            Format::Mkv if text || ["hdmv_pgs_subtitle", "dvd_subtitle", "dvb_subtitle"].contains(&codec.as_str()) => "copy",
            _ => {
                dropped += 1;
                continue;
            }
        };
        c.args(["-map", &format!("0:s:{i}"), &format!("-c:s:{kept}"), encoder]);
        kept += 1;
    }
    dropped
}

fn run(mut c: Command, total: Option<f64>, mut progress: impl FnMut(f64) -> bool) -> Result<()> {
    let mut child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    // Los errores se leen aparte para que FFmpeg no se bloquee si escribe muchos.
    let mut stderr = child.stderr.take().ok_or("Sin salida de FFmpeg")?;
    let errors = std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = stderr.read_to_end(&mut text);
        String::from_utf8_lossy(&text).into_owned()
    });
    let mut last = 0.0;
    let stdout = child.stdout.take().ok_or("Sin salida de FFmpeg")?;
    for line in BufReader::new(stdout).lines().map_while(std::io::Result::ok) {
        if let Some(t) = line.strip_prefix("out_time_us=").and_then(|t| t.parse::<f64>().ok()) {
            last = total.map_or(last, |total| (t / total).clamp(0.0, 1.0));
        }
        if line.starts_with("progress=") && !progress(last) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Cancelado".into());
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let errors = errors.join().unwrap_or_default();
    if status.success() {
        Ok(())
    } else {
        Err(errors.lines().last().unwrap_or("FFmpeg no pudo convertir el archivo").to_string())
    }
}

/// Un cuadro del video en JPG, para la miniatura.
pub fn thumbnail(ffmpeg: &Path, input: &Path, max: u32) -> Result<Vec<u8>> {
    // En videos de menos de medio segundo no hay nada en 0.5: se intenta desde el inicio.
    for at in ["0.5", "0"] {
        let out = command(ffmpeg)
            .args(["-v", "error", "-ss", at, "-i"])
            .arg(input)
            .args(["-map", "0:V:0", "-frames:v", "1", "-vf"])
            .arg(format!("scale={max}:{max}:force_original_aspect_ratio=decrease,format=yuvj420p"))
            .args(["-c:v", "mjpeg", "-q:v", "4", "-f", "image2pipe", "pipe:1"])
            .output()
            .map_err(|e| e.to_string())?;
        if !out.stdout.is_empty() {
            return Ok(out.stdout);
        }
    }
    Err("Sin miniatura".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tracks() {
        let t = tracks(
            "Input #0, matroska,webm, from 'a.mkv':\n  Stream #0:0(eng): Video: h264 (High), yuv420p(tv, bt709), 1920x1080\n  \
             Stream #0:1: Audio: ac3, 48000 Hz\n  Stream #0:2: Audio: aac (LC), 48000 Hz\n  \
             Stream #0:3: Subtitle: hdmv_pgs_subtitle\n  Stream #0:4: Subtitle: subrip (srt)\n",
        );
        assert_eq!(t.video, Some(("h264".into(), true)));
        assert!(!t.hdr && !t.loose_times);
        assert_eq!(t.audio, ["ac3", "aac"]);
        assert_eq!(t.subtitles, ["hdmv_pgs_subtitle", "subrip"]);
        assert!(tracks("Stream #0:0: Audio: mp3").video.is_none());
    }

    #[test]
    fn copies_only_what_fits() {
        let h264 = tracks("Stream #0:0: Video: h264 (High), yuv420p(tv), 1280x720");
        let ten_bit = tracks("Stream #0:0: Video: h264 (High 10), yuv420p10le(tv), 1280x720");
        let xvid = tracks("Input #0, avi, from 'a.avi':\n Stream #0:0: Video: mpeg4 (Simple Profile) (XVID / 0x44495658), yuv420p, 640x480");
        assert!(keeps_video(Format::Mp4, &h264) && keeps_video(Format::Mkv, &h264) && !keeps_video(Format::WebM, &h264));
        assert!(!keeps_video(Format::Mov, &ten_bit) && keeps_video(Format::Mkv, &ten_bit));
        assert!(xvid.loose_times && !keeps_video(Format::Mkv, &xvid));
        assert_eq!(audio_codec(Format::Mp4, "ac3", Quality::High), ("aac", Some("192k")));
        assert_eq!(audio_codec(Format::Mkv, "ac3", Quality::High), ("copy", None));
        assert_eq!(audio_codec(Format::Mp3, "aac", Quality::Light), ("libmp3lame", Some("128k")));
    }

    #[test]
    fn reads_duration() {
        assert_eq!(duration("  Duration: 01:00:02.50, start: 0"), Some(3602.5e6));
        assert_eq!(duration("  Duration: N/A, bitrate: N/A"), None);
    }
}
