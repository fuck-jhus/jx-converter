use crate::{Quality, Result};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// El video ya es H.264 compatible: solo cambia el contenedor.
    pub copy_video: bool,
    pub hdr: bool,
    /// Por pista de audio: `true` si se copia tal cual.
    pub copy_audio: Vec<bool>,
    /// Índices de subtítulos de texto que MP4 admite.
    pub subtitles: Vec<usize>,
    pub dropped_subtitles: usize,
}

/// Lee la descripción de pistas que FFmpeg imprime con `-i`.
pub fn plan(info: &str) -> Result<Plan> {
    let mut plan = Plan::default();
    let (mut has_video, mut subs) = (false, 0);
    for line in info.lines().map(str::trim).filter(|l| l.starts_with("Stream #0")) {
        let after = |kind: &str| line.split_once(kind).map(|(_, r)| r);
        if let Some(v) = after(" Video: ") {
            if has_video || line.contains("(attached pic)") {
                continue;
            }
            has_video = true;
            plan.hdr = v.contains("smpte2084") || v.contains("arib-std-b67");
            let compatible = v.contains("yuv420p(") || v.contains("yuv420p,") || v.contains("yuvj420p");
            plan.copy_video = v.starts_with("h264") && compatible;
        } else if let Some(a) = after(" Audio: ") {
            plan.copy_audio.push(a.starts_with("aac") || a.starts_with("mp3"));
        } else if let Some(s) = after(" Subtitle: ") {
            if ["subrip", "ass", "ssa", "mov_text", "webvtt", "text"].iter().any(|k| s.starts_with(k)) {
                plan.subtitles.push(subs);
            } else {
                plan.dropped_subtitles += 1;
            }
            subs += 1;
        }
    }
    if has_video { Ok(plan) } else { Err("No se encontró video en el archivo".into()) }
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

fn start(ffmpeg: &Path, input: &Path) -> Command {
    let mut c = command(ffmpeg);
    c.args(["-hide_banner", "-v", "error", "-nostats", "-progress", "pipe:1", "-y", "-i"]).arg(input);
    c
}

/// Convierte a MP4. `progress` recibe valores de 0 a 1 y devuelve `false` para cancelar.
pub fn to_mp4(
    ffmpeg: &Path,
    input: &Path,
    output: &Path,
    quality: Quality,
    progress: impl FnMut(f64) -> bool,
) -> Result<Plan> {
    let info = probe(ffmpeg, input)?;
    let plan = plan(&info)?;
    let mut c = start(ffmpeg, input);
    c.args(["-map", "0:V:0", "-map", "0:a?", "-map_metadata", "0"]);
    if plan.copy_video {
        c.args(["-c:v", "copy"]);
    } else {
        let crf = match quality {
            Quality::High => "18",
            Quality::Medium => "23",
            Quality::Light => "28",
        };
        let mut filter = String::new();
        if plan.hdr {
            filter += "zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv,";
        }
        // H.264 en 4:2:0 necesita lados pares.
        filter += "scale=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p";
        c.args(["-c:v", "libx264", "-preset", "veryfast", "-crf", crf, "-vf", &filter]);
    }
    for (i, copy) in plan.copy_audio.iter().enumerate() {
        c.arg(format!("-c:a:{i}")).arg(if *copy { "copy" } else { "aac" });
        if !copy {
            c.arg(format!("-b:a:{i}")).arg("192k");
        }
    }
    for i in &plan.subtitles {
        c.args(["-map", &format!("0:s:{i}")]);
    }
    if !plan.subtitles.is_empty() {
        c.args(["-c:s", "mov_text"]);
    }
    c.args(["-movflags", "+faststart", "-f", "mp4"]).arg(output);
    run(c, duration(&info), progress)?;
    Ok(plan)
}

/// Extrae la primera pista de audio a MP3.
pub fn to_mp3(
    ffmpeg: &Path,
    input: &Path,
    output: &Path,
    quality: Quality,
    progress: impl FnMut(f64) -> bool,
) -> Result<()> {
    let info = probe(ffmpeg, input)?;
    let audio = info.lines().find_map(|l| l.trim().strip_prefix("Stream #0")?.split_once(" Audio: ").map(|(_, a)| a));
    let Some(audio) = audio else { return Err("Este video no tiene audio".into()) };
    let mut c = start(ffmpeg, input);
    c.args(["-map", "0:a:0", "-map_metadata", "0"]);
    if audio.starts_with("mp3") {
        c.args(["-c:a", "copy"]);
    } else {
        let bitrate = match quality {
            Quality::High => "256k",
            Quality::Medium => "192k",
            Quality::Light => "128k",
        };
        // MP3 solo admite estéreo; un audio envolvente se mezcla.
        c.args(["-c:a", "libmp3lame", "-b:a", bitrate, "-ac", "2"]);
    }
    c.args(["-f", "mp3"]).arg(output);
    run(c, duration(&info), progress)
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
    fn plans_streams() {
        let p = plan(
            "  Stream #0:0(eng): Video: h264 (High), yuv420p(tv, bt709), 1920x1080\n  \
             Stream #0:1: Audio: ac3, 48000 Hz\n  Stream #0:2: Audio: aac (LC), 48000 Hz\n  \
             Stream #0:3: Subtitle: hdmv_pgs_subtitle\n  Stream #0:4: Subtitle: subrip (srt)\n",
        )
        .unwrap();
        assert!(p.copy_video && !p.hdr);
        assert_eq!(p.copy_audio, [false, true]);
        assert_eq!((p.subtitles, p.dropped_subtitles), (vec![1], 1));
    }

    #[test]
    fn reads_duration() {
        assert_eq!(duration("  Duration: 01:00:02.50, start: 0"), Some(3602.5e6));
        assert_eq!(duration("  Duration: N/A, bitrate: N/A"), None);
    }

    #[test]
    fn ten_bit_h264_is_reencoded() {
        assert!(!plan("Stream #0:0: Video: h264 (High 10), yuv420p10le(tv), 1280x720").unwrap().copy_video);
        assert!(plan("Stream #0:0: Audio: mp3").is_err());
    }
}
