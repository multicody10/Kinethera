use crate::project::*;
use anyhow::{bail, ensure, Context, Result};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
        Arc,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone)]
pub struct Engine {
    pub runtime: PathBuf,
    pub work: PathBuf,
}
pub struct Job {
    pub dir: PathBuf,
    pub cancel: Arc<AtomicBool>,
    pub tx: Sender<String>,
}
pub fn command(path: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(path);
    c.creation_flags(0x08000000);
    c
}
impl Engine {
    pub fn example(&self) -> Result<Film> {
        let film = self.runtime.parent().unwrap().join("Example/Example.kine");
        if film.exists() {
            Film::load(&film)
        } else {
            Film::demo(&self.work.join("Examples"))
        }
    }
    pub fn discover() -> Result<Self> {
        let exe = std::env::current_exe()?;
        let root = exe.parent().unwrap();
        let base = if root.join("runtime").exists() {
            root.to_owned()
        } else {
            std::env::current_dir()?
        };
        let work = base.join("workspace");
        fs::create_dir_all(&work)?;
        Ok(Self {
            runtime: base.join("runtime"),
            work,
        })
    }
    pub fn job(&self, cancel: Arc<AtomicBool>, tx: Sender<String>) -> Result<Job> {
        let dir = self.work.join(format!(
            "take-{}",
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        fs::create_dir(&dir)?;
        Ok(Job { dir, cancel, tx })
    }
    pub fn ffmpeg(&self) -> Command {
        let exe = self.runtime.join("ffmpeg.exe");
        let mut c = command(if exe.exists() {
            exe
        } else {
            "ffmpeg.exe".into()
        });
        c.args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-y",
        ]);
        c
    }
    pub fn voices(&self) -> Vec<PathBuf> {
        let mut v: Vec<_> = fs::read_dir(&self.runtime)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|v| v == "onnx") && p.with_extension("onnx.json").exists()
            })
            .collect();
        v.sort();
        v
    }
    pub fn ready(&self) -> bool {
        ["sd-cli.exe", "wan.gguf", "umt5.gguf", "vae.safetensors"]
            .iter()
            .all(|p| self.runtime.join(p).is_file())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SamplingProgress {
    pub done: usize,
    pub total: usize,
    pub seconds_per_step: f64,
}
impl SamplingProgress {
    pub fn parse(line: &str) -> Option<Self> {
        // The pinned CLI emits |====>| 3/20 - 12.34s/it - ETA ...
        // Loading bars instead report MB/s or GB/s.
        let (_, suffix) = line.trim().strip_prefix('|')?.split_once('|')?;
        let (count, speed) = suffix.split_once(" - ")?;
        let (done, total) = count.trim().split_once('/')?;
        let (done, total) = (done.trim().parse::<usize>().ok()?, total.trim().parse::<usize>().ok()?);
        if total == 0 || done == 0 || done > total {
            return None;
        }
        let speed = speed.split_whitespace().next()?;
        let seconds_per_step = if let Some(s) = speed.strip_suffix("s/it") {
            s.parse::<f64>().ok()?
        } else {
            1.0 / speed.strip_suffix("it/s")?.parse::<f64>().ok()?
        };
        if !seconds_per_step.is_finite() || seconds_per_step <= 0.0 {
            return None;
        }
        Some(Self { done, total, seconds_per_step })
    }
    fn message(self) -> String {
        format!("Sampling {}/{} - {:.2}s/it", self.done, self.total, self.seconds_per_step)
    }
    pub fn from_status(status: &str) -> Option<Self> {
        let suffix = status.strip_prefix("Sampling ")?;
        Self::parse(&format!("|| {suffix}"))
    }

}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct StageProgress {
    pub stage: String,
    pub done: usize,
    pub total: usize,
    pub unit: String,
    pub seconds_per_unit: f64,
}
impl StageProgress {
    pub fn from_status(status: &str) -> Option<Self> {
        if let Some(p) = SamplingProgress::from_status(status) {
            return Some(Self {
                stage: "Denoising".into(), done: p.done, total: p.total,
                unit: "steps".into(), seconds_per_unit: p.seconds_per_step,
            });
        }
        let p: Self = serde_json::from_str(status.strip_prefix("progress:")?).ok()?;
        (p.total > 0 && p.done <= p.total && p.seconds_per_unit.is_finite()
            && p.seconds_per_unit >= 0.0).then_some(p)
    }
    pub fn remaining(&self) -> f64 {
        (self.total - self.done) as f64 * self.seconds_per_unit
    }
}
#[derive(Clone, Copy)]
enum LogMode {
    Sampling(usize),
    LipSync,
    Media(&'static str),
}

fn media_duration(line: &str) -> Option<f64> {
    let (_, rest) = line.split_once("Duration: ")?;
    let mut parts = rest.split(',').next()?.trim().split(':');
    let hours: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    let duration = hours * 3600.0 + minutes * 60.0 + seconds;
    (duration.is_finite() && duration > 0.0).then_some(duration.min(60.0))
}

fn lip_progress(line: &str) -> Option<usize> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    if v["type"].as_str()? != "progress" {
        return None;
    }
    let value = v["value"].as_f64()?;
    (0.0..=1.0).contains(&value).then_some((value * 1000.0).round() as usize)
}

struct InferenceLog {
    reader: File,
    line: Vec<u8>,
    mode: LogMode,
    started: Instant,
    duration: Option<f64>,
    reported: usize,
    sampling: bool,
    decoding: bool,
    last: Option<String>,
}
impl InferenceLog {
    fn poll(&mut self, job: &Job) {
        // The engine flushes progress records to the shared log. Read only new
        // bytes; CR and ANSI erase-line delimiters matter for redirected output.
        let mut bytes = [0; 16384];
        for _ in 0..4 {
            let Ok(n) = self.reader.read(&mut bytes) else { break };
            if n == 0 { break; }
            for &b in &bytes[..n] {
                if matches!(b, b'\r' | b'\n' | 0x1b) {
                    self.record(job);
                    self.line.clear();
                } else if self.line.len() < 8192 {
                    self.line.push(b);
                }
            }
        }
    }
    fn record(&mut self, job: &Job) {
        let raw = String::from_utf8_lossy(&self.line);
        let line = raw.trim().trim_start_matches("[K").trim();
        match self.mode {
            LogMode::LipSync => {
                if let Some(done) = lip_progress(line) {
                    if done > self.reported {
                        self.reported = done;
                        job.progress("Analyzing mouth shapes", done, 1000, "‰", self.started.elapsed());
                    }
                }
                return;
            }
            LogMode::Media(stage) => {
                if self.duration.is_none() {
                    self.duration = media_duration(line);
                }
                if let Some(us) = line.strip_prefix("out_time_us=").and_then(|s| s.parse::<u64>().ok()) {
                    let done = (us / 10000) as usize;
                    if done > self.reported {
                        self.reported = done;
                        if let Some(duration) = self.duration {
                            let total = (duration * 100.0).ceil().max(1.0) as usize;
                            job.progress(stage, done.min(total), total, "centiseconds", self.started.elapsed());
                        } else {
                            job.status(format!("{stage} / {:.1}s of media processed", us as f64 / 1e6));
                        }
                    }
                }
                return;
            }
            LogMode::Sampling(_) => {}
        }
        let lower = line.to_ascii_lowercase();
        let message = if let Some(p) = SamplingProgress::parse(line) {
            // VAE tiles can also use s/it. Do not count them as denoising.
            if !matches!(self.mode, LogMode::Sampling(steps) if steps == p.total) || self.decoding {
                return;
            }
            self.sampling = true;
            p.message()
        } else if self.sampling && lower.contains("decod") && (lower.contains("vae") || lower.contains("latent") || lower.contains("video") || lower.contains("image")) {
            self.sampling = false;
            self.decoding = true;
            "Decoding model output".into()
        } else if lower.contains("sampling") && !lower.contains("sampling method") && !lower.contains("sampling_method") {
            if self.sampling || self.decoding { return; }
            "Starting denoising / first step".into()
        } else if !self.sampling && !self.decoding && (lower.contains("encode prompt") || lower.contains("encoding prompt") || lower.contains("computing condition")) {
            "Encoding prompt".into()
        } else if !self.sampling && !self.decoding && (lower.contains("loading") || lower.contains("load tensors")) {
            "Loading model weights".into()
        } else {
            return;
        };
        if self.last.as_ref() != Some(&message) {
            job.status(message.clone());
            self.last = Some(message);
        }
    }
}

impl Job {
    pub fn status(&self, s: impl Into<String>) {
        let _ = self.tx.send(s.into());
    }
    pub fn progress(&self, stage: &str, done: usize, total: usize, unit: &str, elapsed: Duration) {
        if total == 0 || done > total {
            return;
        }
        let p = StageProgress {
            stage: stage.into(), done, total, unit: unit.into(),
            seconds_per_unit: if done == 0 { 0.0 } else { elapsed.as_secs_f64() / done as f64 },
        };
        if let Ok(json) = serde_json::to_string(&p) {
            self.status(format!("progress:{json}"));
        }
    }
    pub fn check(&self) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Relaxed), "Job cancelled");
        Ok(())
    }
    pub fn run(&self, c: &mut Command, input: Option<&str>) -> Result<()> {
        self.run_inner(c, input, None)
    }
    pub fn run_inference(&self, c: &mut Command, steps: usize) -> Result<()> {
        self.run_inner(c, None, Some(LogMode::Sampling(steps)))
    }
    fn run_media(&self, c: &mut Command, stage: &'static str) -> Result<()> {
        self.run_inner(c, None, Some(LogMode::Media(stage)))
    }
    fn run_inner(&self, c: &mut Command, input: Option<&str>, mode: Option<LogMode>) -> Result<()> {
        self.check()?;
        let log = self.dir.join(format!(
            "{}.log",
            Path::new(c.get_program())
                .file_stem()
                .unwrap()
                .to_string_lossy()
        ));
        let f = File::create(&log)?;
        let mut tracker = mode.and_then(|mode| {
            File::open(&log).ok().map(|reader| InferenceLog {
                reader, line: Vec::new(), mode, started: Instant::now(), duration: None, reported: 0, sampling: false, decoding: false, last: None,
            })
        });
        let mut child = c
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(f.try_clone()?)
            .stderr(f)
            .spawn()
            .with_context(|| format!("Cannot start {:?}", c.get_program()))?;
        if let Some(t) = input {
            let _ = writeln!(
                child.stdin.take().unwrap(),
                "{}",
                t.replace(['\r', '\n'], " ")
            );
        }
        loop {
            if let Some(tracker) = &mut tracker {
                tracker.poll(self);
            }
            if let Some(exit) = child.try_wait()? {
                if let Some(tracker) = &mut tracker {
                    tracker.poll(self);
                    tracker.record(self);
                }
                if !exit.success() {
                    let mut f = File::open(&log)?;
                    let mut b = Vec::new();
                    f.seek(SeekFrom::Start(f.metadata()?.len().saturating_sub(512)))?;
                    f.read_to_end(&mut b)?;
                    bail!(
                        "{} failed ({exit}). {} • {}",
                        c.get_program().to_string_lossy(),
                        String::from_utf8_lossy(&b).trim(),
                        log.display()
                    )
                }
                return Ok(());
            }
            if self.check().is_err() {
                let _ = child.kill();
                let _ = child.wait();
                bail!("Job cancelled");
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

#[derive(Clone)]
pub struct Video {
    pub mode: usize,
    pub quality: usize,
    pub frames: usize,
    pub steps: usize,
    pub cfg: f32,
    pub cpu: bool,
    pub budget: f32,
    pub include_actor: bool,
}
impl Default for Video {
    fn default() -> Self {
        Self {
            mode: 0,
            quality: 1,
            frames: 25,
            steps: 20,
            cfg: 5.,
            cpu: false,
            budget: 5.5,
            include_actor: false,
        }
    }
}
pub const GEN_SIZES: [(u32, u32); 4] = [(256, 160), (448, 256), (640, 352), (832, 480)];
pub trait VideoModel {
    fn generate(&self, e: &Engine, j: &Job, p: &Film, index: usize, v: &Video) -> Result<PathBuf>;
}
pub struct Wan;
impl VideoModel for Wan {
    fn generate(&self, e: &Engine, j: &Job, p: &Film, index: usize, v: &Video) -> Result<PathBuf> {
        ensure!(
            e.ready(),
            "Wan files are missing. Run setup.ps1 in the application folder."
        );
        let s = &p.shots[index];
        ensure!(!s.prompt.trim().is_empty(), "Enter a video prompt");
        let (w, h) = GEN_SIZES[v.quality];
        let mut prompt = s.prompt.clone();
        if v.include_actor {
            if let Some(a) = s.actor {
                prompt.push_str(", ");
                prompt.push_str(&p.cast[a].description);
            }
        }
        let mut c = command(e.runtime.join("sd-cli.exe"));
        let out = j.dir.join("wan.avi");
        c.arg("-M")
            .arg("vid_gen")
            .arg("--diffusion-model")
            .arg(e.runtime.join("wan.gguf"))
            .arg("--vae")
            .arg(e.runtime.join("vae.safetensors"))
            .arg("--t5xxl")
            .arg(e.runtime.join("umt5.gguf"))
            .args([
                "--backend",
                if v.cpu { "cpu" } else { "cuda0" },
                "--mmap",
                "--vae-tiling",
                "--batched-cfg",
                "off",
                "--flow-shift",
                "5",
                "--sampling-method",
                "euler",
                "--fps",
                "12",
            ])
            .arg("-W")
            .arg(w.to_string())
            .arg("-H")
            .arg(h.to_string())
            .arg("--steps")
            .arg(v.steps.to_string())
            .arg("--video-frames")
            .arg(v.frames.to_string())
            .arg("--cfg-scale")
            .arg(v.cfg.to_string())
            .arg("-s")
            .arg(s.seed.to_string())
            .arg("-p")
            .arg(prompt)
            .arg("-n")
            .arg(&s.negative)
            .arg("-o")
            .arg(&out);
        if !v.cpu {
            c.arg("--max-vram").arg(v.budget.to_string());
        }
        if v.mode == 1 {
            ensure!(s.still.is_some(), "Choose a reference image first");
            let mut shot = s.clone();
            shot.clip = None;
            shot.camera = 0;
            shot.fade = 0.;
            if !v.include_actor {
                shot.actor = None;
            }
            let img = crate::render::Scene::load(p, &shot)?.frame(0, w, h)?;
            let init = j.dir.join("reference.png");
            img.save(&init)?;
            c.arg("-i").arg(init);
        }
        j.status(format!(
            "Initializing Wan 2.2   /   {} frames   /   {} steps   /   {}",
            v.frames,
            v.steps,
            if v.cpu { "CPU" } else { "CUDA" }
        ));
        j.run_inference(&mut c, v.steps)?;
        ensure!(out.is_file(), "Wan returned no clip");
        Ok(out)
    }
}
pub fn import_video(e: &Engine, j: &Job, path: &Path, s: &mut Shot) -> Result<()> {
    j.status("Preparing editable frames");
    let dir = j.dir.join("frames");
    fs::create_dir(&dir)?;
    j.run_media(
        e.ffmpeg()
            .args(["-loglevel", "info", "-nostats", "-progress", "pipe:1"])
            .arg("-i")
            .arg(path)
            .args([
                "-an",
                "-vf",
                "fps=24,scale='min(iw,1920)':'min(ih,1080)':force_original_aspect_ratio=decrease:force_divisible_by=2",
                "-frames:v",
                "1440",
                "-q:v",
                "2",
                "-start_number",
                "0",
            ])
            .arg(dir.join("%05d.jpg")),
        "Preparing editable frames",
    )?;
    let n = fs::read_dir(&dir)?.count();
    ensure!(n > 0, "No usable video frames");
    s.clip = Some(dir);
    s.source_frames = n;
    s.frames = n;
    s.trim = 0;
    s.camera = 0;
    Ok(())
}
pub fn pcm(e: &Engine, j: &Job, src: &Path) -> Result<PathBuf> {
    let wav = j.dir.join("sound.wav");
    j.status("Converting audio to PCM");
    j.run_media(
        e.ffmpeg()
            .args(["-loglevel", "info", "-nostats", "-progress", "pipe:1"])
            .arg("-i")
            .arg(src)
            .args([
                "-vn",
                "-t",
                "60",
                "-ac",
                "1",
                "-ar",
                "24000",
                "-c:a",
                "pcm_s16le",
            ])
            .arg(&wav),
        "Converting audio",
    )?;
    Ok(wav)
}
pub fn speech(
    e: &Engine,
    j: &Job,
    s: &mut Shot,
    model: Option<&Path>,
    recording: Option<&Path>,
    speed: f32,
) -> Result<()> {
    let raw = j.dir.join("dialogue.wav");
    if recording.is_none() {
        ensure!(!s.dialogue.trim().is_empty(), "Type some dialogue first");
        j.status("Synthesizing dialogue with Piper");
        let model = model.context("No Piper voice installed")?;
        let mut cmd = command(e.runtime.join("piper/piper.exe"));
        cmd.arg("-m")
            .arg(model)
            .arg("-f")
            .arg(&raw)
            .arg("--length_scale")
            .arg((1. / speed).to_string());
        j.run(&mut cmd, Some(&s.dialogue))?;
    }
    let wav = pcm(e, j, recording.unwrap_or(&raw))?;
    j.status("Analyzing mouth shapes with Rhubarb");
    let data = j.dir.join("mouth.json");
    let mut c = command(
        e.runtime
            .join("Rhubarb-Lip-Sync-1.14.0-Windows/rhubarb.exe"),
    );
    c.args(["--machineReadable", "-r", "phonetic", "-f", "json", "-o"])
        .arg(&data)
        .arg(&wav);
    j.run_inner(&mut c, None, Some(LogMode::LipSync))?;
    j.status("Applying dialogue and mouth cues");
    #[derive(serde::Deserialize)]
    struct Data {
        #[serde(rename = "mouthCues")]
        cues: Vec<Cue>,
    }
    s.cues = serde_json::from_slice::<Data>(&fs::read(data)?)?.cues;
    let duration = hound::WavReader::open(&wav)?.duration() as usize;
    s.frames = s
        .frames
        .max((duration + ((s.offset * RATE as f32) as usize)).div_ceil(RATE / FPS))
        .min(1440);
    s.voice = Some(wav);
    Ok(())
}

#[cfg(test)]
mod progress_tests {
    use super::{lip_progress, media_duration, SamplingProgress, StageProgress};

    #[test]
    fn parses_media_and_lip_sync() {
        assert_eq!(lip_progress(r#"{"type":"progress","value":0.42}"#), Some(420));
        assert_eq!(lip_progress(r#"{"type":"progress","value":1.5}"#), None);
        assert_eq!(media_duration("Duration: 00:00:12.50, start: 0.0"), Some(12.5));
        assert_eq!(media_duration("Duration: 00:02:00.00, start: 0.0"), Some(60.0));
        assert_eq!(media_duration("Duration: N/A"), None);
        assert!(StageProgress::from_status("unmeasured").is_none());
        let p = StageProgress::from_status(r#"progress:{"stage":"Rendering","done":25,"total":100,"unit":"frames","seconds_per_unit":0.2}"#).unwrap();
        assert_eq!(p.stage, "Rendering");
        assert_eq!(p.remaining(), 15.0);
        assert!(StageProgress::from_status(r#"progress:{"stage":"Invalid","done":101,"total":100,"unit":"frames","seconds_per_unit":0.2}"#).is_none());
    }

    #[test]
    fn parses_sampling_not_weight_loading() {
        let p = SamplingProgress::parse("  |====>   | 3/20 - 12.50s/it - ETA 3:32").unwrap();
        assert_eq!((p.done, p.total), (3, 20));
        assert_eq!(super::StageProgress::from_status(&p.message()).unwrap().remaining(), 212.5);
        let p = SamplingProgress::parse("  |========| 8/8 - 2.00it/s").unwrap();
        assert_eq!(p.seconds_per_step, 0.5);
        assert_eq!(super::StageProgress::from_status(&p.message()).unwrap().remaining(), 0.0);
        assert!(SamplingProgress::parse("  |########| 3/20 - 120.00MB/s").is_none());
        assert!(SamplingProgress::parse("|| 21/20 - 1.0s/it").is_none());
        assert!(SamplingProgress::parse("|| 0/20 - first step").is_none());
        assert!(SamplingProgress::parse("|| 1/20 - 0.00it/s").is_none());
        assert_eq!(SamplingProgress::from_status(&p.message()), Some(p));
    }
}
