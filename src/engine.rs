use crate::project::*;
use anyhow::{bail, ensure, Context, Result};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    hash::{Hash, Hasher},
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
    pub fn rife_ready(&self) -> bool {
        self.runtime.join("rife/rife-ncnn-vulkan.exe").is_file()
            && self.runtime.join("rife/rife-v4.6").is_dir()
    }
    pub fn upscale_ready(&self) -> bool {
        self.runtime.join("realesrgan/realesrgan-ncnn-vulkan.exe").is_file()
            && self.runtime.join("realesrgan/models/realesrgan-x4plus.param").is_file()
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
const DECODING_STAGE: &str = "Decoding model output";

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct DecodeEstimate {
    pub seconds: f64,
    pub samples: u32,
}
impl DecodeEstimate {
    pub fn from_status(status: &str) -> Option<Self> {
        let estimate: Self = serde_json::from_str(status.strip_prefix("decode-estimate:")?).ok()?;
        (estimate.seconds.is_finite() && estimate.seconds > 0.0 && estimate.samples > 0).then_some(estimate)
    }
    fn status(self) -> Option<String> {
        serde_json::to_string(&self).ok().map(|s| format!("decode-estimate:{s}"))
    }
    fn update(previous: Option<Self>, seconds: f64) -> Self {
        let samples = previous.map_or(1, |p| p.samples.saturating_add(1));
        let weight = 1.0 / f64::from(samples.min(5));
        Self { seconds: previous.map_or(seconds, |p| p.seconds * (1.0 - weight) + seconds * weight), samples }
    }
}

struct DecodeHistory {
    path: PathBuf,
    estimate: Option<DecodeEstimate>,
}
impl DecodeHistory {
    fn new(work: &Path, command: &Command) -> Self {
        // Local configuration key: never persist prompts, seeds, input or output paths.
        // All other options (including backend, model, dimensions, frames, VRAM and tiling)
        // participate. Changing the executable invalidates old estimates.
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        "decode-history-v1".hash(&mut hasher);
        std::env::var_os("COMPUTERNAME").hash(&mut hasher);
        command.get_program().hash(&mut hasher);
        if let Ok(meta) = fs::metadata(command.get_program()) {
            meta.len().hash(&mut hasher);
            meta.modified().ok().hash(&mut hasher);
        }
        let mut args = command.get_args();
        while let Some(arg) = args.next() {
            if matches!(arg.to_str(), Some("-p" | "-n" | "-s" | "-o" | "-i")) {
                arg.hash(&mut hasher);
                args.next();
            } else {
                arg.hash(&mut hasher);
            }
        }
        let path = work.join("decoding-history").join(format!("{:016x}.json", hasher.finish()));
        let estimate = fs::read_to_string(&path).ok()
            .and_then(|s| DecodeEstimate::from_status(&format!("decode-estimate:{s}")));
        Self { path, estimate }
    }
    fn save(&self, seconds: f64) {
        if !seconds.is_finite() || seconds <= 0.0 { return; }
        let estimate = DecodeEstimate::update(self.estimate, seconds);
        // Best effort: timing history must never cause a generation to fail.
        if let (Some(parent), Ok(json)) = (self.path.parent(), serde_json::to_vec(&estimate)) {
            if fs::create_dir_all(parent).is_ok() {
                let _ = fs::write(&self.path, json);
            }
        }
    }
}

#[derive(Default)]
struct DecodeTiles {
    total: usize,
    done: usize,
    seconds: f64,
}
impl DecodeTiles {
    fn begin(&mut self, total: usize) -> Option<StageProgress> {
        if total == 0 { return None; }
        *self = Self { total, ..Self::default() };
        Some(self.progress())
    }
    fn record(&mut self, p: SamplingProgress) -> Option<StageProgress> {
        // Require the explicit tile-count log: other backend iteration bars
        // must not masquerade as decoding, even during a decode stage.
        if self.total != p.total || p.done <= self.done { return None; }
        self.seconds += p.seconds_per_step * (p.done - self.done) as f64;
        self.done = p.done;
        Some(self.progress())
    }
    fn progress(&self) -> StageProgress {
        StageProgress {
            stage: DECODING_STAGE.into(), done: self.done, total: self.total,
            unit: "tiles".into(),
            seconds_per_unit: if self.done == 0 { 0.0 } else { self.seconds / self.done as f64 },
        }
    }
}

fn decode_tile_count(line: &str) -> Option<usize> {
    let (_, suffix) = line.rsplit_once("processing ")?;
    let count = suffix.trim().strip_suffix(" tiles")?.parse::<usize>().ok()?;
    (count > 0).then_some(count)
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
    decode_started: Option<Instant>,
    decode_tiles: DecodeTiles,
    decode_history: Option<DecodeHistory>,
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
        let message = if self.sampling && lower.contains("decod") && (lower.contains("vae") || lower.contains("latent") || lower.contains("video") || lower.contains("image")) {
            self.sampling = false;
            self.decoding = true;
            self.decode_started = Some(Instant::now());
            if let Some(status) = self.decode_history.as_ref().and_then(|h| h.estimate).and_then(DecodeEstimate::status) {
                job.status(DECODING_STAGE);
                job.status(status);
                self.last = Some(DECODING_STAGE.into());
                return;
            }
            DECODING_STAGE.into()
        } else if self.decoding {
            if let Some(total) = decode_tile_count(&lower) {
                // A retry can choose a different tile layout; start a fresh pass.
                if let Some(p) = self.decode_tiles.begin(total) {
                    job.stage_progress(&p);
                }
            } else if let Some(p) = SamplingProgress::parse(line) {
                if let Some(p) = self.decode_tiles.record(p) {
                    job.stage_progress(&p);
                }
            }
            return;
        } else if let Some(p) = SamplingProgress::parse(line) {
            if !matches!(self.mode, LogMode::Sampling(steps) if steps == p.total) {
                return;
            }
            self.sampling = true;
            p.message()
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
    pub fn subjob(&self, name: &str) -> Result<Self> {
        let dir = self.dir.join(name);
        fs::create_dir(&dir)?;
        Ok(Self { dir, cancel: self.cancel.clone(), tx: self.tx.clone() })
    }
    pub fn progress(&self, stage: &str, done: usize, total: usize, unit: &str, elapsed: Duration) {
        if total == 0 || done > total {
            return;
        }
        let p = StageProgress {
            stage: stage.into(), done, total, unit: unit.into(),
            seconds_per_unit: if done == 0 { 0.0 } else { elapsed.as_secs_f64() / done as f64 },
        };
        self.stage_progress(&p);
    }
    fn stage_progress(&self, p: &StageProgress) {
        if let Ok(json) = serde_json::to_string(p) {
            self.status(format!("progress:{json}"));
        }
    }
    pub fn check(&self) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Relaxed), "Job cancelled");
        Ok(())
    }
    pub fn run(&self, c: &mut Command, input: Option<&str>) -> Result<()> {
        self.run_inner(c, input, None, None, None)
    }
    pub fn run_inference(&self, c: &mut Command, steps: usize, work: &Path) -> Result<()> {
        let history = DecodeHistory::new(work, c);
        self.run_inner(c, None, Some(LogMode::Sampling(steps)), None, Some(history))
    }
    pub fn run_media(&self, c: &mut Command, stage: &'static str) -> Result<()> {
        self.run_inner(c, None, Some(LogMode::Media(stage)), None, None)
    }
    fn run_frames(&self, c: &mut Command, output: &Path, total: usize, stage: &str) -> Result<()> {
        self.run_inner(c, None, None, Some((output, total, stage)), None)
    }
    fn run_inner(&self, c: &mut Command, input: Option<&str>, mode: Option<LogMode>,
        frame_progress: Option<(&Path, usize, &str)>, decode_history: Option<DecodeHistory>) -> Result<()> {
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
                reader, line: Vec::new(), mode, started: Instant::now(), duration: None, reported: 0, sampling: false, decoding: false,
                decode_started: None, decode_tiles: DecodeTiles::default(), decode_history, last: None,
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
        let started = Instant::now();
        let mut last_scan = Instant::now();
        let mut reported = 0;
        loop {
            if let Some((dir, total, stage)) = frame_progress {
                if last_scan.elapsed() >= Duration::from_secs(1) {
                    let count = fs::read_dir(dir).into_iter().flatten().flatten()
                        .filter(|entry| entry.path().extension().is_some_and(|x| x == "png"))
                        .count().min(total);
                    if count > reported {
                        self.progress(stage, count, total, "frames", started.elapsed());
                        reported = count;
                    }
                    last_scan = Instant::now();
                }
            }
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
                if !self.cancel.load(Ordering::Relaxed) {
                    if let Some(tracker) = &tracker {
                        if let (Some(start), Some(history)) = (tracker.decode_started, &tracker.decode_history) {
                            history.save(start.elapsed().as_secs_f64());
                        }
                    }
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
    pub interpolate: bool,
    pub upscale: bool,
    pub auto_extend: bool,
    pub model: usize,
    pub encoder: usize,
    pub sampler: usize,
    pub scheduler: usize,
    pub flow_shift: f32,
    pub native_fps: usize,
    pub offload: bool,
    pub vae_tile: usize,
    pub temporal_tiling: bool,
}
impl Default for Video {
    fn default() -> Self {
        Self {
            mode: 0,
            quality: 2,
            frames: 33,
            steps: 30,
            cfg: 6.,
            cpu: false,
            budget: 5.5,
            include_actor: false,
            interpolate: false,
            upscale: false,
            auto_extend: true,
            model: 0,
            encoder: 0,
            sampler: 0,
            scheduler: 0,
            flow_shift: 3.,
            native_fps: 24,
            offload: true,
            vae_tile: 256,
            temporal_tiling: false,
        }
    }
}
pub const GEN_SIZES: [(u32, u32); 5] = [(256, 160), (448, 256), (640, 352), (832, 480), (1280, 704)];
pub const WAN_MODELS: [(&str, &str); 3] = [("Q4_K_M", "wan.gguf"), ("Q6_K", "wan-q6.gguf"), ("Q8_0", "wan-q8.gguf")];
pub const WAN_ENCODERS: [(&str, &str); 2] = [("Q4_K_M", "umt5.gguf"), ("Q8_0", "umt5-q8.gguf")];
pub const WAN_SAMPLERS: [&str; 5] = ["euler", "heun", "dpm++2m", "res_multistep", "ipndm"];
pub const WAN_SCHEDULERS: [&str; 3] = ["auto", "discrete", "simple"];
pub const WAN_LENGTHS: [usize; 8] = [5, 13, 25, 33, 49, 81, 97, 121];
pub const WAN_NEGATIVE_ZH: &str = "色调艳丽，过曝，静态，细节模糊不清，字幕，风格，作品，画作，画面，静止，整体发灰，最差质量，低质量，JPEG压缩残留，丑陋的，残缺的，多余的手指，画得不好的手部，画得不好的脸部，畸形的，毁容的，形态畸形的肢体，手指融合，静止不动的画面，杂乱的背景，三条腿，背景人很多，倒着走";
pub const WAN_NEGATIVE_EN: &str = "Oversaturated colors, overexposure, static imagery, blurred details, subtitles, stylized artwork, paintings, still frames, overall gray tones, worst quality, low quality, JPEG artifacts, ugly, incomplete, extra fingers, poorly drawn hands, poorly drawn faces, malformed, disfigured, deformed limbs, fused fingers, motionless scenes, cluttered background, three legs, crowded background, walking backward";
impl Video {
    pub fn timeline_frames(&self) -> usize {
        self.frames * FPS / self.native_fps
    }
    pub fn boundary_frames(&self) -> usize {
        FPS / self.native_fps
    }
    pub fn profile(&mut self, profile: usize) {
        // These profiles are starting points, not benchmarked quality guarantees.
        let (quality, frames, steps, cfg, shift) = match profile {
            0 => (0, 13, 12, 5., 3.),
            1 => (2, 33, 30, 6., 3.),
            2 => (3, 49, 40, 6., 3.),
            3 => (3, 33, 50, 6., 3.),
            _ => (4, 121, 50, 5., 5.),
        };
        self.quality = quality;
        self.frames = frames;
        self.steps = steps;
        self.cfg = cfg;
        self.flow_shift = shift;
        self.sampler = 0;
        self.scheduler = 0;
        self.native_fps = 24;
        self.offload = true;
        self.interpolate = false;
        if profile == 3 || profile == 4 {
            self.upscale = false;
            self.auto_extend = false;
        }
    }
    fn validate(&self, e: &Engine) -> Result<()> {
        ensure!(self.quality < GEN_SIZES.len() && self.model < WAN_MODELS.len()
            && self.encoder < WAN_ENCODERS.len() && self.sampler < WAN_SAMPLERS.len()
            && self.scheduler < WAN_SCHEDULERS.len(), "Invalid Wan configuration");
        ensure!(matches!(self.native_fps, 12 | 24) && WAN_LENGTHS.contains(&self.frames)
            && (2..=50).contains(&self.steps) && (1.0..=9.0).contains(&self.cfg)
            && (1.0..=10.0).contains(&self.flow_shift)
            && matches!(self.vae_tile, 128 | 256 | 512), "Invalid Wan sampling parameters");
        for name in [WAN_MODELS[self.model].1, WAN_ENCODERS[self.encoder].1, "vae.safetensors", "sd-cli.exe"] {
            ensure!(e.runtime.join(name).is_file(), "Missing {name}. Run setup.ps1 with the appropriate model option.");
        }
        Ok(())
    }
}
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
        v.validate(e)?;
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
            .arg(e.runtime.join(WAN_MODELS[v.model].1))
            .arg("--vae")
            .arg(e.runtime.join("vae.safetensors"))
            .arg("--t5xxl")
            .arg(e.runtime.join(WAN_ENCODERS[v.encoder].1))
            .args([
                "--backend",
                if v.cpu { "cpu" } else { "cuda0" },
                "--mmap",
                "--vae-tiling",
                "--batched-cfg",
                "off",
                "--flow-shift",
                &v.flow_shift.to_string(),
                "--sampling-method",
                WAN_SAMPLERS[v.sampler],
                "--fps",
                &v.native_fps.to_string(),
                "--vae-tile-size",
                &format!("{0}x{0}", v.vae_tile),
                "-v",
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
        if v.scheduler != 0 {
            c.arg("--scheduler").arg(WAN_SCHEDULERS[v.scheduler]);
        }
        if v.temporal_tiling {
            c.args(["--temporal-tiling", "--extra-tiling-args", "temporal_tile_frames=4,temporal_decode_frames=1"]);
        }
        if !v.cpu {
            c.arg("--max-vram").arg(v.budget.to_string());
            if v.offload { c.arg("--offload-to-cpu"); }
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
        // Preserve the exact invocation, prompts, seed, input and model paths locally.
        let args: Vec<_> = c.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        fs::write(j.dir.join("wan-inference.json"), serde_json::to_vec_pretty(&serde_json::json!({
            "backend_commit": "9e2415c", "program": c.get_program().to_string_lossy(),
            "arguments": args, "resolution": [w, h], "frames": v.frames,
            "output_fps": v.native_fps, "steps": v.steps, "seed": s.seed,
            "model": WAN_MODELS[v.model].0, "encoder": WAN_ENCODERS[v.encoder].0,
            "interpolation": v.interpolate && v.native_fps == 12, "upscale": v.upscale
        }))?)?;
        j.status(format!(
            "Initializing Wan 2.2   /   {} frames   /   {} steps   /   {}",
            v.frames,
            v.steps,
            if v.cpu { "CPU" } else { "CUDA" }
        ));
        j.run_inference(&mut c, v.steps, &e.work)?;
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
                "fps=24,scale='min(iw,1920)':'min(ih,1080)':force_original_aspect_ratio=decrease:force_divisible_by=2:flags=lanczos",
                "-frames:v",
                "1440",
                "-q:v",
                "1",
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
    s.enhanced = false;
    s.frames = n;
    s.trim = 0;
    s.camera = 0;
    Ok(())
}

fn image_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files = fs::read_dir(dir)?.filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "png" || x == "jpg"))
        .collect::<Vec<_>>();
    files.sort();
    ensure!(!files.is_empty(), "Enhancement produced no frames");
    Ok(files)
}

fn normalize_frames(job: &Job, input: &Path, output: &Path) -> Result<usize> {
    let files = image_files(input)?;
    fs::create_dir(output)?;
    let started = Instant::now();
    for (i, path) in files.iter().enumerate() {
        job.check()?;
        let img = crate::render::read_image(path)?;
        let img = if img.width() > 1920 || img.height() > 1080 {
            img.resize(1920, 1080, image::imageops::FilterType::Lanczos3)
        } else { img };
        let mut out = File::create(output.join(format!("{i:05}.jpg")))?;
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 97)
            .encode_image(&img)?;
        if i % 4 == 0 || i + 1 == files.len() {
            job.progress("Preparing enhanced frames", i + 1, files.len(), "frames", started.elapsed());
        }
    }
    Ok(files.len())
}

pub fn upscale_take(e: &Engine, j: &Job, s: &mut Shot) -> Result<()> {
    if s.enhanced { return Ok(()); }
    ensure!(e.upscale_ready(), "Install optional Real-ESRGAN via setup-quality.ps1");
    let src = s.clip.as_ref().context("Generate or import a video first")?;
    let output = j.dir.join("upscaled");
    fs::create_dir(&output)?;
    j.status("Real-ESRGAN neural super resolution");
    let root = e.runtime.join("realesrgan");
    let mut cmd = command(root.join("realesrgan-ncnn-vulkan.exe"));
    cmd.current_dir(&root).arg("-i").arg(src).arg("-o").arg(&output)
        .arg("-m").arg(root.join("models"))
        .args(["-n", "realesrgan-x4plus", "-s", "4", "-t", "128", "-j", "1:1:1", "-f", "png"]);
    j.run_frames(&mut cmd, &output, s.source_frames, "Real-ESRGAN super resolution")?;
    let dest = j.dir.join("enhanced-frames");
    let count = normalize_frames(j, &output, &dest)?;
    ensure!(count == s.source_frames, "Upscaler returned an unexpected frame count");
    s.clip = Some(dest);
    s.enhanced = true;
    Ok(())
}

fn import_generated(e: &Engine, j: &Job, path: &Path, s: &mut Shot, v: &Video) -> Result<()> {
    if !v.interpolate || v.native_fps == FPS {
        return import_video(e, j, path, s);
    }
    ensure!(e.rife_ready(), "Install optional RIFE via setup-quality.ps1");
    let raw = j.dir.join("native-frames");
    fs::create_dir(&raw)?;
    j.status("Extracting native video frames");
    j.run_media(
        e.ffmpeg().args(["-loglevel", "info", "-nostats", "-progress", "pipe:1"])
            .arg("-i").arg(path).args(["-an", "-vf", "fps=12", "-start_number", "0"])
            .arg(raw.join("%05d.png")), "Extracting native frames")?;
    let n = image_files(&raw)?.len();
    ensure!(n >= 2, "RIFE needs at least two native frames");
    let output = j.dir.join("interpolated");
    fs::create_dir(&output)?;
    let root = e.runtime.join("rife");
    j.status("RIFE neural frame interpolation");
    let mut cmd = command(root.join("rife-ncnn-vulkan.exe"));
    cmd.current_dir(&root).arg("-i").arg(&raw).arg("-o").arg(&output)
        .arg("-m").arg(root.join("rife-v4.6"))
        .arg("-n").arg((n * 2).to_string())
        .args(["-j", "1:1:1", "-f", "%08d.png"]);
    if v.cpu { cmd.args(["-g", "-1"]); }
    j.run_frames(&mut cmd, &output, n * 2, "RIFE frame interpolation")?;
    let dest = j.dir.join("frames");
    let count = normalize_frames(j, &output, &dest)?;
    ensure!(count == n * 2, "Interpolator returned an unexpected frame count");
    s.clip = Some(dest);
    s.source_frames = count;
    s.enhanced = false;
    s.frames = count;
    s.trim = 0;
    s.camera = 0;
    Ok(())
}

pub fn dialogue_frames(s: &Shot) -> Result<usize> {
    let Some(path) = &s.voice else { return Ok(0) };
    let wav = hound::WavReader::open(path)?;
    Ok(((wav.duration() as f64 / wav.spec().sample_rate as f64 + s.offset as f64)
        * FPS as f64).ceil().min(1440.0) as usize)
}

// Extend using a fresh Wan image-conditioned segment at each boundary. The
// source take remains immutable; only publish a replacement after all segments succeed.
pub fn continue_take(e: &Engine, j: &Job, film: &Film, s: &mut Shot, v: &Video, target: usize) -> Result<()> {
    let target = target.clamp(1, 1440);
    let original = s.clip.clone().context("Generate a take before continuing")?;
    ensure!(!s.prompt.trim().is_empty(), "A continuation requires a video prompt");
    let start = s.trim.min(s.source_frames.saturating_sub(1));
    let available = s.source_frames.saturating_sub(start);
    ensure!(available > 0, "Empty source take");
    if target <= available {
        s.frames = s.frames.max(target);
        return Ok(());
    }
    let dest = j.dir.join("continued-frames");
    fs::create_dir(&dest)?;
    let mut count = 0;
    let started = Instant::now();
    for i in start..s.source_frames {
        j.check()?;
        fs::copy(original.join(format!("{i:05}.jpg")), dest.join(format!("{count:05}.jpg")))?;
        count += 1;
    }
    while count < target {
        j.check()?;
        j.status(format!("Continuing motion / {:.1} of {:.1} seconds", count as f32 / FPS as f32, target as f32 / FPS as f32));
        let part = j.subjob(&format!("segment-{count}"))?;
        let mut cfg = v.clone();
        cfg.mode = 1;
        cfg.include_actor = false;
        cfg.upscale = false;
        let mut reference = s.clone();
        reference.still = Some(dest.join(format!("{:05}.jpg", count - 1)));
        reference.clip = None;
        reference.actor = None;
        reference.seed = s.seed.wrapping_add(count as u32);
        if v.include_actor {
            if let Some(a) = s.actor.and_then(|i| film.cast.get(i)) {
                reference.prompt.push_str(", ");
                reference.prompt.push_str(&a.description);
            }
        }
        reference.prompt.push_str(", continuous motion, same scene, consistent composition and lighting");
        let need = target - count;
        let ratio = FPS / v.native_fps;
        cfg.frames = WAN_LENGTHS.into_iter()
            .find(|n| (n - 1) * ratio >= need).unwrap_or(121).min(v.frames.max(5));
        let mut context = film.clone();
        context.shots = vec![reference.clone()];
        let video = Wan.generate(e, &part, &context, 0, &cfg)?;
        import_generated(e, &part, &video, &mut reference, &cfg)?;
        if s.enhanced && e.upscale_ready() {
            upscale_take(e, &part.subjob("continuation-enhance")?, &mut reference)?;
        }
        let dir = reference.clip.context("Missing continuation frames")?;
        let skip = cfg.boundary_frames();
        ensure!(reference.source_frames > skip, "Continuation returned too few frames");
        // Drop the conditioning frame, accounting for the source playback rate.
        for i in skip..reference.source_frames {
            j.check()?;
            if count >= target { break; }
            fs::copy(dir.join(format!("{i:05}.jpg")), dest.join(format!("{count:05}.jpg")))?;
            count += 1;
        }
        j.progress("Extending shot", count, target, "frames", started.elapsed());
    }
    s.clip = Some(dest);
    s.source_frames = count;
    s.enhanced = s.enhanced && e.upscale_ready();
    s.trim = 0;
    s.frames = target;
    Ok(())
}

pub fn generate_take(e: &Engine, j: &Job, film: &Film, index: usize, v: &Video) -> Result<Shot> {
    let mut s = film.shots[index].clone();
    let wanted = dialogue_frames(&s)?;
    let base = j.subjob("initial-take")?;
    let file = Wan.generate(e, &base, film, index, v)?;
    import_generated(e, &base, &file, &mut s, v)?;
    if v.include_actor && v.mode == 1 { s.actor = None; }
    if wanted > s.frames {
        if v.auto_extend {
            continue_take(e, j, film, &mut s, v, wanted)?;
        } else {
            s.frames = wanted;
        }
    }
    if v.upscale {
        upscale_take(e, &j.subjob("super-resolution")?, &mut s)?;
    }
    Ok(s)
}

pub fn match_dialogue(e: &Engine, j: &Job, film: &Film, s: &mut Shot, v: &Video) -> Result<()> {
    let target = dialogue_frames(s)?.max(s.frames);
    let available = s.source_frames.saturating_sub(s.trim);
    if target > available && s.clip.is_some() && v.auto_extend && e.ready() && !s.prompt.trim().is_empty() {
        continue_take(e, &j.subjob("dialogue-continuation")?, film, s, v, target)?;
        if v.upscale { upscale_take(e, &j.subjob("dialogue-upscale")?, s)?; }
    } else {
        s.frames = s.frames.max(target);
    }
    Ok(())
}

pub fn music_pcm(e: &Engine, j: &Job, src: &Path) -> Result<PathBuf> {
    let wav = j.dir.join("music.wav");
    j.status("Converting stereo soundtrack");
    j.run_media(e.ffmpeg().args(["-loglevel", "info", "-nostats", "-progress", "pipe:1"])
        .arg("-i").arg(src).args(["-vn", "-t", "60", "-ac", "2", "-ar", "24000", "-c:a", "pcm_s16le"])
        .arg(&wav), "Converting stereo soundtrack")?;
    Ok(wav)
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
    j.run_inner(&mut c, None, Some(LogMode::LipSync), None, None)?;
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
    use super::{decode_tile_count, lip_progress, media_duration, DecodeEstimate, DecodeTiles, SamplingProgress, StageProgress};

    #[test]
    fn measures_decode_tiles_and_retries() {
        assert_eq!(decode_tile_count("[VERBOSE] processing 6 tiles"), Some(6));
        assert_eq!(decode_tile_count("processing 0 tiles"), None);
        assert_eq!(decode_tile_count("processing 6 steps"), None);
        let mut tiles = DecodeTiles::default();
        let first = SamplingProgress::parse("|| 1/6 - 8.00s/it").unwrap();
        assert!(tiles.record(first).is_none());
        let start = tiles.begin(6).unwrap();
        assert_eq!((start.done, start.total, start.seconds_per_unit), (0, 6, 0.0));
        let progress = tiles.record(first).unwrap();
        assert_eq!((progress.done, progress.total, progress.unit.as_str()), (1, 6, "tiles"));
        assert_eq!(progress.remaining(), 40.0);
        assert!(tiles.record(first).is_none());
        assert!(tiles.record(SamplingProgress::parse("|| 2/20 - 5.00s/it").unwrap()).is_none());
        let next = tiles.record(SamplingProgress::parse("|| 2/6 - 12.00s/it").unwrap()).unwrap();
        assert_eq!(next.seconds_per_unit, 10.0);
        assert_eq!(next.remaining(), 40.0);
        let retry = tiles.begin(9).unwrap();
        assert_eq!((retry.done, retry.total), (0, 9));
    }

    #[test]
    fn historical_decode_estimate_is_validated_and_smoothed() {
        let first = DecodeEstimate::update(None, 60.0);
        let second = DecodeEstimate::update(Some(first), 80.0);
        assert_eq!((second.seconds, second.samples), (70.0, 2));
        assert_eq!(DecodeEstimate::from_status(&second.status().unwrap()).unwrap().seconds, 70.0);
        assert!(DecodeEstimate::from_status(r#"decode-estimate:{"seconds":0,"samples":1}"#).is_none());
        assert!(DecodeEstimate::from_status(r#"decode-estimate:{"seconds":12,"samples":0}"#).is_none());
    }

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

#[cfg(test)]
mod wan_config_tests {
    use super::*;
    #[test]
    fn profiles_and_continuation_timing() {
        let mut v = Video::default();
        assert_eq!(v.timeline_frames(), 33);
        assert_eq!(v.boundary_frames(), 1);
        v.native_fps = 12;
        assert_eq!(v.timeline_frames(), 66);
        assert_eq!(v.boundary_frames(), 2);
        v.profile(3);
        assert_eq!(GEN_SIZES[v.quality], (832, 480));
        assert_eq!((v.frames, v.steps, v.cfg, v.flow_shift), (33, 50, 6., 3.));
        assert!(!v.interpolate && !v.upscale && !v.auto_extend);
        v.profile(4);
        assert_eq!(GEN_SIZES[v.quality], (1280, 704));
        assert_eq!(v.frames, 121);
        assert!(WAN_LENGTHS.iter().all(|n| n % 4 == 1));
    }
}
