use crate::{engine::*, project::*};
use anyhow::{bail, ensure, Context, Result};
use image::{
    imageops::{self, FilterType},
    GenericImageView, RgbImage, RgbaImage,
};
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
    process::Stdio,
    time::Instant,
};

pub fn read_image(path: &Path) -> Result<image::DynamicImage> {
    let reader = image::ImageReader::open(path)
        .with_context(|| format!("Missing media {}", path.display()))?
        .with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(320 * 1024 * 1024);
    let mut reader = reader;
    reader.limits(limits);
    Ok(reader.decode()?)
}
pub struct Scene {
    shot: Shot,
    still: Option<RgbImage>,
    actor: Option<(Actor, RgbaImage)>,
    scaled: Option<RgbaImage>,
    last: Option<(usize, RgbImage)>,
}
impl Scene {
    pub fn load(p: &Film, s: &Shot) -> Result<Self> {
        let still = if s.clip.is_none() {
            s.still
                .as_ref()
                .map(|path| read_image(path).map(|img| img.into_rgb8()))
                .transpose()?
        } else {
            None
        };
        let actor = if let Some(i) = s.actor {
            let a = p.cast[i].clone();
            let img = read_image(&a.image)?.into_rgba8();
            Some((a, img))
        } else {
            None
        };
        Ok(Self {
            shot: s.clone(),
            still,
            actor,
            scaled: None,
            last: None,
        })
    }
    pub fn matches(&self, p: &Film, i: usize) -> bool {
        let s = &p.shots[i];
        &self.shot == s && self.actor.as_ref().map(|a| &a.0) == s.actor.map(|v| &p.cast[v])
    }
    pub fn frame(&mut self, f: usize, w: u32, h: u32) -> Result<RgbImage> {
        let s = &self.shot;
        let t = f as f32 / (s.frames - 1).max(1) as f32;
        let ease = t * t * (3. - 2. * t);
        let z = 1.
            + s.zoom
                * match s.camera {
                    1 => ease,
                    2 => 1. - ease,
                    3 | 4 => 1.,
                    _ => 0.,
                };
        let pan = match s.camera {
            3 => 1. - ease,
            4 => ease,
            _ => 0.5,
        };
        let src = if let Some(dir) = &s.clip {
            let index = s.source_index(f);
            if self.last.as_ref().is_none_or(|v| v.0 != index) {
                self.last = Some((
                    index,
                    read_image(&dir.join(format!("{index:05}.jpg")))?.into_rgb8(),
                ));
            }
            self.last.as_ref().map(|v| &v.1)
        } else {
            self.still.as_ref()
        };
        let mut out = if let Some(src) = src {
            let (sw, sh) = src.dimensions();
            let scale = (sw as f32 / w as f32).min(sh as f32 / h as f32) / z;
            let cw = ((w as f32 * scale).round() as u32).clamp(1, sw);
            let ch = ((h as f32 * scale).round() as u32).clamp(1, sh);
            let crop = src.view(((sw - cw) as f32 * pan) as u32, (sh - ch) / 2, cw, ch);
            imageops::resize(&*crop, w, h, if w > 768 { FilterType::Lanczos3 } else { FilterType::Triangle })
        } else {
            RgbImage::from_pixel(w, h, image::Rgb([12, 15, 22]))
        };
        if let Some((a, actor)) = &self.actor {
            let ah = (h as f32 * s.size).max(1.) as u32;
            let aw =
                ((ah as f32 * actor.width() as f32 / actor.height() as f32).round() as u32).max(1);
            ensure!(aw <= w * 6, "Character is too wide. Reduce its scale.");
            if self
                .scaled
                .as_ref()
                .is_none_or(|im| im.dimensions() != (aw, ah))
            {
                self.scaled = Some(imageops::resize(actor, aw, ah, FilterType::Lanczos3));
            }
            let left = (s.x * w as f32) as i32 - aw as i32 / 2;
            let top = (s.y * h as f32) as i32 - ah as i32;
            for (x, y, pix) in self.scaled.as_ref().unwrap().enumerate_pixels() {
                let (dx, dy) = (left + x as i32, top + y as i32);
                if pix[3] == 0 || dx < 0 || dy < 0 || dx >= w as i32 || dy >= h as i32 {
                    continue;
                }
                let q = out.get_pixel_mut(dx as u32, dy as u32);
                let alpha = pix[3] as u32;
                for k in 0..3 {
                    q[k] = ((alpha * pix[k] as u32 + (255 - alpha) * q[k] as u32) / 255) as u8;
                }
            }
            let time = f as f32 / FPS as f32 - s.offset;
            if s.sync && !s.cues.is_empty() {
                let idx = s.cues.partition_point(|c| c.end <= time);
                let cue = s
                    .cues
                    .get(idx)
                    .filter(|c| c.start <= time)
                    .map_or("X", |c| c.value.as_str());
                let (wide, open) = match cue {
                    "B" => (1., 0.19),
                    "C" => (0.91, 0.44),
                    "D" => (0.90, 0.79),
                    "E" => (0.67, 0.62),
                    "F" => (0.48, 0.44),
                    "G" => (0.93, 0.25),
                    "H" => (0.85, 0.40),
                    _ => (0.78, 0.065),
                };
                let cx = left + (aw as f32 * a.mx) as i32;
                let cy = top + (ah as f32 * a.my) as i32;
                let rx = (aw as f32 * a.width * wide * 0.5).max(1.);
                let ry = (aw as f32 * a.width * open * 0.5).max(1.);
                for dy in -(ry as i32)..=ry as i32 {
                    for dx in -(rx as i32)..=rx as i32 {
                        let (x, y) = ((cx + dx) as u32, (cy + dy) as u32);
                        if x < w
                            && y < h
                            && (dx as f32 / rx).powi(2) + (dy as f32 / ry).powi(2) <= 1.
                        {
                            out.put_pixel(
                                x,
                                y,
                                image::Rgb(if dy as f32 > ry * 0.37 {
                                    [212, 92, 106]
                                } else if (dy as f32) < -ry * 0.42 {
                                    [232, 223, 202]
                                } else {
                                    [41, 14, 34]
                                }),
                            );
                        }
                    }
                }
            }
        }
        let fade = fade(s, f as f32 / FPS as f32);
        if fade < 1. {
            for c in out.as_mut() {
                *c = (*c as f32 * fade) as u8;
            }
        }
        Ok(out)
    }
}
fn fade(s: &Shot, t: f32) -> f32 {
    if s.fade > 0. {
        (t.min(s.frames as f32 / FPS as f32 - t) / s.fade).clamp(0., 1.)
    } else {
        1.
    }
}
fn samples(path: Option<&Path>) -> Result<Vec<[i16; 2]>> {
    let Some(path) = path else { return Ok(vec![]) };
    let mut r = hound::WavReader::open(path).with_context(|| format!("Cannot read {}", path.display()))?;
    let channels = r.spec().channels;
    ensure!(r.spec().sample_rate == RATE as u32 && (channels == 1 || channels == 2),
        "Use audio import to convert this file");
    let mut input = r.samples::<i16>();
    let mut out = Vec::new();
    for _ in 0..RATE * 60 {
        let Some(left) = input.next() else { break };
        let left = left?;
        let right = if channels == 2 { input.next().context("Incomplete stereo sample")?? } else { left };
        out.push([left, right]);
    }
    Ok(out)
}
fn normalization_gain(samples: &[[i16; 2]], target: f32) -> f32 {
    let peak = samples.iter().flat_map(|frame| frame.iter())
        .map(|&v| (v as f32 / 32768.0).abs()).fold(0.0_f32, f32::max);
    if peak < 0.001 { 1.0 } else { (target / peak).min(2.0) }
}
fn limit_sample(x: f32) -> i16 {
    // Smooth compression above the knee, with -1 dBFS sample peak headroom.
    let knee = 0.65;
    let ceiling = 0.89125;
    let a = x.abs();
    let level = if a <= knee { a } else {
        knee + (ceiling - knee) * ((a - knee) / (ceiling - knee)).tanh()
    };
    (x.signum() * level * 32767.0) as i16
}
pub fn mix(p: &Film, start: usize, path: &Path) -> Result<()> {
    mix_inner(p, start, path, None)
}
fn mix_inner(p: &Film, start: usize, path: &Path, job: Option<&Job>) -> Result<()> {
    let started = Instant::now();
    let total = p.total().saturating_sub(start) * (RATE / FPS);
    let mut written = 0usize;
    let mut w = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 2,
            sample_rate: RATE as u32,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    let mut skip = start * (RATE / FPS);
    for s in &p.shots {
        let len = s.frames * (RATE / FPS);
        if skip >= len {
            skip -= len;
            continue;
        }
        let voice = samples(s.voice.as_deref())?;
        let music = samples(s.audio.as_deref())?;
        let voice_norm = normalization_gain(&voice, 0.80);
        let music_norm = normalization_gain(&music, 0.75);
        let mut rng = s.seed | 1;
        let mut low = 0.;
        let mut slow = 0.;
        let offset = (s.offset * RATE as f32) as usize;
        for k in 0..len {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            let noise = rng as f32 / 2147483648. - 1.;
            low += 0.08 * (noise - low);
            slow += 0.008 * (noise - slow);
            if k < skip {
                continue;
            }
            if written % RATE == 0 {
                if let Some(j) = job {
                    j.check()?;
                    j.progress("Mixing soundtrack", written, total, "samples", started.elapsed());
                }
            }
            let t = k as f32 / RATE as f32;
            let tone = |freq: f32| (std::f32::consts::TAU * t * freq).sin();
            let bg = if !music.is_empty() {
                let frame = music[k % music.len()];
                [frame[0] as f32 / 32768., frame[1] as f32 / 32768.]
            } else {
                let value = match s.bed {
                    1 => slow * (0.8 + 0.36 * tone(0.23)) + 0.075 * low,
                    2 => 0.16 * noise + 0.31 * low + if rng % 9000 < 12 { 0.3 } else { 0. },
                    3 => (low * 0.7 + slow * 0.8 + 0.045 * noise) * (0.6 + 0.4 * tone(0.19)),
                    4 => {
                        (0.14 * tone(146.83)
                            + 0.11 * tone(220.)
                            + 0.07 * tone(293.66)
                            + 0.05 * tone(369.99) * (1. + tone(0.31)))
                            * (0.72 + 0.28 * tone(0.16))
                    }
                    _ => 0.,
                };
                [value, value]
            };
            let speech = k
                .checked_sub(offset)
                .and_then(|i| voice.get(i))
                .copied()
                .unwrap_or([0, 0]);
            let ramp = (k.min(len - k) as f32 / 480.).min(1.) * fade(s, t);
            for channel in 0..2 {
                let dialogue = speech[channel] as f32 / 32768.;
                let sample = (bg[channel] * s.volume * music_norm + dialogue * s.gain * voice_norm) * ramp;
                w.write_sample(limit_sample(sample))?;
            }
            written += 1;
        }
        skip = 0;
    }
    if let Some(j) = job {
        j.check()?;
        j.progress("Mixing soundtrack", written, total, "samples", started.elapsed());
    }
    w.finalize()?;
    Ok(())
}
pub fn export(e: &Engine, j: &Job, p: &Film, out: &Path) -> Result<()> {
    p.validate()?;
    j.status("Mixing soundtrack");
    let wav = j.dir.join("mix.wav");
    mix_inner(p, 0, &wav, Some(j))?;
    j.check()?;
    j.status("Starting video encoder");
    let (w, h) = SIZES[p.resolution];
    let size = format!("{w}x{h}");
    let tmp = out.with_file_name(format!(
        ".kinethera-{}-{}.mp4",
        std::process::id(),
        j.dir.file_name().unwrap().to_string_lossy()
    ));
    let log = j.dir.join("encode.log");
    let mut child = e
        .ffmpeg()
        .args([
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-s",
            &size,
            "-framerate",
            "24",
            "-i",
            "pipe:0",
            "-i",
        ])
        .arg(&wav)
        .args([
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "15",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-ar",
            "48000",
            "-movflags",
            "+faststart",
        ])
        .arg(&tmp)
        .stdin(Stdio::piped())
        .stderr(File::create(&log)?)
        .spawn()
        .context("Start FFmpeg")?;
    let result = (|| -> Result<()> {
        let mut pipe = child.stdin.take().unwrap();
        let mut done = 0;
        let total = p.total();
        let started = Instant::now();
        for s in &p.shots {
            let mut scene = Scene::load(p, s)?;
            for f in 0..s.frames {
                j.check()?;
                if done % 6 == 0 {
                    j.progress("Rendering and encoding frames", done, total, "frames", started.elapsed());
                }
                pipe.write_all(scene.frame(f, w, h)?.as_raw())?;
                done += 1;
            }
        }
        j.progress("Rendering and encoding frames", done, total, "frames", started.elapsed());
        Ok(())
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    if result.is_ok() {
        j.status("Finalizing MP4");
    }
    let status = loop {
        if let Some(status) = child.try_wait()? { break status; }
        if j.check().is_err() {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&tmp);
            bail!("Job cancelled");
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    if result.is_err() || !status.success() {
        let _ = fs::remove_file(&tmp);
        result?;
        bail!("Encoding failed. See {}", log.display());
    }
    fs::rename(&tmp, out)
        .with_context(|| format!("Finished video remains at {}", tmp.display()))?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audio_length_and_seek() {
        let mut p = Film::new();
        p.shots[0].bed = 3;
        let dir = std::env::temp_dir();
        let path = dir.join(format!("kinethera-{}.wav", std::process::id()));
        mix(&p, 0, &path).unwrap();
        let all = samples(Some(&path)).unwrap();
        assert_eq!(all.len(), 96000);
        assert!(all.iter().any(|x| *x != [0, 0]));
        mix(&p, 48, &path).unwrap();
        assert_eq!(samples(Some(&path)).unwrap(), all[48000..]);
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn limiter_preserves_headroom() {
        assert_eq!(limit_sample(0.0), 0);
        assert_eq!(normalization_gain(&[[0, 0]], 0.8), 1.0);
        assert_eq!(normalization_gain(&[[100, 100]], 0.8), 2.0);
        assert!(limit_sample(4.0) <= 29204);
        assert!(limit_sample(-4.0) >= -29204);
        assert_eq!(limit_sample(0.5), 16383);
    }
    #[test]
    fn blank_frame() {
        let p = Film::new();
        let mut sc = Scene::load(&p, &p.shots[0]).unwrap();
        assert_eq!(sc.frame(0, 64, 36).unwrap().dimensions(), (64, 36));
    }
}
