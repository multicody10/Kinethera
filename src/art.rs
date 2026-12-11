use anyhow::Result;
use image::{Rgb, RgbImage, Rgba, RgbaImage};
use std::path::Path;
fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t.clamp(0., 1.)) as u8)
}
fn noise(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    (x ^ (x >> 16)) as f32 / u32::MAX as f32
}
fn wave(x: f32) -> f32 {
    let f = x.fract();
    noise(x as u32) * (1. - f) + noise(x as u32 + 1) * f
}
fn sky(i: u32) -> RgbImage {
    let (w, h) = (1920, 1080);
    let (top, mid, low, sun) = [
        (
            [28, 34, 68],
            [194, 97, 100],
            [255, 180, 104],
            [255, 241, 177],
        ),
        (
            [13, 36, 70],
            [65, 126, 157],
            [245, 173, 136],
            [255, 235, 192],
        ),
        ([7, 12, 38], [46, 55, 105], [129, 93, 140], [190, 227, 249]),
    ][i as usize];
    let sx = [0.65, 0.29, 0.47][i as usize];
    let sy = [0.38, 0.30, 0.24][i as usize];
    let mut img = RgbImage::new(w, h);
    for px in 0..w {
        let x = px as f32 / w as f32;
        let ridges: [f32; 6] = std::array::from_fn(|l| {
            let k = l as f32;
            let u = x + 7. * k + 23. * i as f32;
            0.49 + 0.043 * k - (x - sx).abs() * 0.38
                + (wave(u * 8.) - 0.5) * 0.135
                + (wave(u * 26.) - 0.5) * 0.054
                + (wave(u * 91.) - 0.5) * 0.026
                + wave(u * 430.) * 0.011
        });
        for py in 0..h {
            let y = py as f32 / h as f32;
            let water = y > 0.714;
            let n = noise(py * 2053 + px);
            let ripple =
                (wave(y * 390. + x * 6.) - 0.5) * 0.034 + (wave(y * 990. + x * 24.) - 0.5) * 0.018;
            let v = if water { 1.428 - y + ripple } else { y };
            let mut col = if v < 0.36 {
                mix(top, mid, v / 0.36)
            } else {
                mix(mid, low, (v - 0.36) / 0.22)
            };
            let dx = (x - sx) * 1.778;
            let d = (dx * dx + (v - sy).powi(2)).sqrt();
            col = mix(col, sun, 0.36 * (-d * 5.).exp());
            if n > 0.99960 && v < 0.32 {
                col = mix(col, [255, 248, 200], 0.68);
            }
            if d < [0.094, 0.062, 0.046][i as usize] {
                col = sun;
            }
            for (l, &edge) in ridges.iter().enumerate() {
                if v >= edge {
                    let haze = ((v - edge) * 3.).min(0.30);
                    col = mix(
                        [12, 20, 39],
                        low,
                        (5 - l) as f32 * 0.108 + haze * (6 - l) as f32 / 6.,
                    );
                }
            }
            if water {
                col = mix(col, top, 0.3 + (y - 0.714) * 1.4 + ripple * 4.);
                if dx.abs() < (0.05 + 0.5 * (y - 0.714)) * wave(y * 600.) && ripple > 0.004 {
                    col = mix(col, sun, 0.56);
                }
            }
            let vignette = 1. - 0.26 * ((x - 0.5).powi(2) + (y - 0.5).powi(2));
            img.put_pixel(
                px,
                py,
                Rgb(col.map(|c| (c as f32 * vignette + (n - 0.5) * 5.) as u8)),
            );
        }
    }
    for j in 0..460 {
        let x = noise(j + 712) * 1.06 - 0.03;
        let edge = (x - 0.49).abs() * 2.;
        let base = (1.07 - 0.23 * edge.powi(4) + wave(x * 9. + 3.) * 0.05) * h as f32;
        let height = (0.036 + noise(j + 311) * 0.33) * edge.powi(3) * h as f32 + 50.;
        let center = (x * w as f32) as i32;
        for row in 0..height as i32 {
            let t = row as f32 / height;
            let radius =
                (t.powf(0.8) * height * (0.044 + 0.065 * wave(t * 19. + j as f32)) + 1.) as i32;
            let y = base as i32 - height as i32 + row;
            for a in -radius..=radius {
                let b = y + a.abs() / 2;
                if (0..h as i32).contains(&b) && (0..w as i32).contains(&(center + a)) {
                    img.put_pixel((center + a) as u32, b as u32, Rgb([6, 12, 24]));
                }
            }
        }
    }
    img
}
fn robot() -> RgbaImage {
    RgbaImage::from_fn(800, 960, |px, py| {
        let x = px as f32 / 800. - 0.5;
        let y = py as f32 / 960.;
        let mut c = [0, 0, 0, 0];
        let mut layer = |cx: f32, cy: f32, w: f32, h: f32, r: f32, color: [u8; 3]| {
            let dx = (x - cx).abs() - w + r;
            let dy = (y - cy).abs() - h + r;
            if dx.max(0.).hypot(dy.max(0.)) <= r {
                let light = (0.96 - 0.23 * (x - cx) / w - 0.10 * (y - cy) / h).clamp(0.45, 1.24);
                let [a, b, d] = color.map(|u| (u as f32 * light) as u8);
                c = [a, b, d, 255];
            }
        };
        let ink = [22, 33, 54];
        let white = [222, 218, 193];
        let orange = [238, 105, 45];
        let cyan = [95, 239, 255];
        layer(0., 0.075, 0.009, 0.061, 0.008, ink);
        layer(0., 0.028, 0.029, 0.024, 0.023, orange);
        for z in [-1., 1.] {
            layer(z * 0.315, 0.855, 0.099, 0.196, 0.095, ink);
            layer(z * 0.315, 0.796, 0.106, 0.142, 0.098, orange);
            layer(z * 0.422, 0.34, 0.068, 0.11, 0.047, ink);
            layer(z * 0.453, 0.34, 0.037, 0.069, 0.025, orange);
        }
        layer(0., 0.62, 0.153, 0.13, 0.035, ink);
        layer(0., 0.89, 0.265, 0.248, 0.138, white);
        layer(0., 0.686, 0.228, 0.049, 0.046, orange);
        layer(0., 0.328, 0.444, 0.232, 0.186, white);
        layer(0., 0.333, 0.382, 0.172, 0.144, ink);
        for z in [-1., 1.] {
            layer(z * 0.157, 0.308, 0.032, 0.049, 0.031, cyan);
        }
        layer(0., 0.852, 0.125, 0.071, 0.024, ink);
        layer(0., 0.846, 0.075, 0.013, 0.011, cyan);
        Rgba(c)
    })
}
pub fn prepare(dir: &Path) -> Result<()> {
    for i in 0..3 {
        let path = dir.join(format!("vista{i}.png"));
        if !path.exists() {
            sky(i).save(path)?;
        }
    }
    let path = dir.join("nova.png");
    if !path.exists() {
        robot().save(path)?;
    }
    Ok(())
}
