use crate::{
    engine::{command, Engine, Job},
    project::RATE,
};
use anyhow::{ensure, Result};
use image::GrayImage;
use std::{
    f32::consts::TAU,
    path::{Path, PathBuf},
    time::Instant,
};

// Riffusion encodes time in 10 ms columns and frequency in 512 HTK mel bands.
// Reconstruct directly at the project rate since the model stops at 10 kHz.
const N: usize = 4096;
const HOP: usize = RATE / 100;
const RECONSTRUCTION_PASSES: usize = 32;
struct Fourier {
    rev: Vec<usize>,
    roots: Vec<(f32, f32)>,
}
impl Fourier {
    fn new() -> Self {
        Self {
            rev: (0..N)
                .map(|i| i.reverse_bits() >> (usize::BITS - N.ilog2()))
                .collect(),
            roots: (0..N / 2)
                .map(|i| (-TAU * i as f32 / N as f32).sin_cos())
                .collect(),
        }
    }
    fn transform(&self, x: &mut [(f32, f32)], inverse: bool) {
        for (i, &j) in self.rev.iter().enumerate() {
            if i < j {
                x.swap(i, j);
            }
        }
        for stage in 1..=N.ilog2() {
            let n = 1 << stage;
            for group in x.chunks_exact_mut(n) {
                let (a, b) = group.split_at_mut(n / 2);
                for (k, (p, q)) in a.iter_mut().zip(b).enumerate() {
                    let (mut s, c) = self.roots[k * N / n];
                    if inverse {
                        s = -s;
                    }
                    let r = q.0 * c - q.1 * s;
                    let i = q.1 * c + q.0 * s;
                    *q = (p.0 - r, p.1 - i);
                    p.0 += r;
                    p.1 += i;
                }
            }
        }
        if inverse {
            for p in x {
                p.0 /= N as f32;
                p.1 /= N as f32;
            }
        }
    }
}
fn invert(img: &GrayImage, seed: u32, job: &Job, dest: &Path) -> Result<()> {
    ensure!(
        img.dimensions() == (512, 512),
        "Unexpected spectrogram dimensions"
    );
    job.status("Preparing spectrogram for waveform reconstruction");
    let nx = img.width() as usize;
    let bins = N / 2 + 1;
    let mel = |hz: f32| 2595. * (1. + hz / 700.).log10();
    let bin = |m: usize| {
        (700. * (10f32.powf(m as f32 * mel(10000.) / 513. / 2595.) - 1.)) * N as f32 / RATE as f32
    };
    let mut target = vec![0.; nx * bins];
    for k in 0..bins {
        let f = k as f32 * RATE as f32 / N as f32;
        let m = (mel(f) / mel(10000.) * 513. - 1.).clamp(0., 511.);
        if f > 10000. {
            continue;
        }
        let lo = m as usize;
        let hi = (lo + 1).min(511);
        let frac = m - lo as f32;
        for col in 0..nx {
            let power = |row: usize| {
                let v = 1. - img.get_pixel(col as u32, 511 - row as u32)[0] as f32 / 255.;
                v.powi(4) / (0.5 * (bin(row + 2) - bin(row))).max(1.)
            };
            target[col * bins + k] = power(lo) * (1. - frac) + power(hi) * frac;
        }
    }
    let fft = Fourier::new();
    let len = (nx - 1) * HOP + N;
    let mut audio = vec![0.; len];
    let mut accum = vec![0.; len];
    let mut norm = vec![0.; len];
    let win: Vec<_> = (0..N)
        .map(|i| {
            let v = (i as f32 - (N - 2400) as f32 / 2.) / 2400.;
            if (0.0..=1.).contains(&v) {
                0.5 - 0.5 * (TAU * v).cos()
            } else {
                0.
            }
        })
        .collect();
    for col in 0..nx {
        for (i, &v) in win.iter().enumerate() {
            norm[col * HOP + i] += v * v;
        }
    }
    let mut spec = vec![(0., 0.); N];
    let mut rng = seed.max(1);
    job.status("Reconstructing waveform");
    let started = Instant::now();
    for pass in 0..RECONSTRUCTION_PASSES {
        job.check()?;
        accum.fill(0.);
        for col in 0..nx {
            if col % 16 == 0 {
                job.check()?;
                job.progress("Reconstructing waveform", pass * nx + col, RECONSTRUCTION_PASSES * nx, "columns", started.elapsed());
            }
            let base = col * HOP;
            if pass > 0 {
                for (k, x) in spec.iter_mut().enumerate() {
                    *x = (audio[base + k] * win[k], 0.);
                }
                fft.transform(&mut spec, false);
            }
            for k in 0..bins {
                let (a, b) = if pass > 0 {
                    let (r, i) = spec[k];
                    let norm = (r * r + i * i).sqrt().max(1e-12);
                    (r / norm, i / norm)
                } else {
                    rng ^= rng << 13;
                    rng ^= rng >> 17;
                    rng ^= rng << 5;
                    let (s, c) = (rng as f32 / u32::MAX as f32 * TAU).sin_cos();
                    (c, s)
                };
                let v = target[col * bins + k];
                spec[k] = (v * a, if k == 0 || k == N / 2 { 0. } else { v * b });
                if k > 0 && k < N / 2 {
                    spec[N - k] = (spec[k].0, -spec[k].1);
                }
            }
            fft.transform(&mut spec, true);
            for k in 0..N {
                accum[base + k] += spec[k].0 * win[k];
            }
        }
        for k in 0..len {
            audio[k] = accum[k] / norm[k].max(0.03);
        }
    }
    job.progress("Reconstructing waveform", RECONSTRUCTION_PASSES * nx, RECONSTRUCTION_PASSES * nx, "columns", started.elapsed());
    job.check()?;
    job.status("Writing generated audio");
    let audio = &audio[N / 2..N / 2 + (nx - 1) * HOP];
    let peak = audio.iter().fold(0.0_f32, |a, b| a.max(b.abs()));
    ensure!(peak > 1e-9, "The generated spectrogram was silent");
    let mut out = hound::WavWriter::create(
        dest,
        hound::WavSpec {
            channels: 1,
            sample_rate: RATE as u32,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    for (i, &x) in audio.iter().enumerate() {
        let envelope = (i.min(audio.len() - 1 - i) as f32 / 240.).min(1.);
        out.write_sample((x / peak * 24000. * envelope) as i16)?;
    }
    out.finalize()?;
    Ok(())
}
pub fn generate(
    e: &Engine,
    j: &Job,
    prompt: &str,
    seed: u32,
    cpu: bool,
    budget: f32,
) -> Result<PathBuf> {
    ensure!(!prompt.trim().is_empty(), "Describe the sound first");
    let model = e.runtime.join("riffusion.safetensors");
    ensure!(model.is_file(), "Riffusion weights are missing");
    let spec = j.dir.join("spectrogram.png");
    j.status("Generating a Riffusion spectrogram");
    let mut cmd = command(e.runtime.join("sd-cli.exe"));
    cmd.arg("-m")
        .arg(model)
        .args([
            "--backend",
            if cpu { "cpu" } else { "cuda0" },
            "--mmap",
            "--steps",
            "36",
            "--cfg-scale",
            "7",
            "--sampling-method",
            "euler",
            "-W",
            "512",
            "-H",
            "512",
        ])
        .arg("-s")
        .arg(seed.to_string())
        .arg("-p")
        .arg(prompt)
        .arg("-o")
        .arg(&spec);
    if !cpu {
        cmd.arg("--max-vram").arg(budget.to_string());
    }
    j.run_inference(&mut cmd, 36, &e.work)?;
    let path = j.dir.join("riffusion.wav");
    invert(&image::open(spec)?.into_luma8(), seed, j, &path)?;
    Ok(path)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fourier_roundtrip() {
        let mut x = vec![(0., 0.); N];
        x[25] = (0.4, -0.2);
        let f = Fourier::new();
        f.transform(&mut x, false);
        f.transform(&mut x, true);
        assert!((x[25].0 - 0.4).abs() < 0.0001);
        assert!(x[24].0.abs() < 0.0001);
    }
}
