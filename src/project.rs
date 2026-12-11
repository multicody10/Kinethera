use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const FPS: usize = 24;
pub const RATE: usize = 24000;
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Actor {
    pub name: String,
    pub description: String,
    pub image: PathBuf,
    pub mx: f32,
    pub my: f32,
    pub width: f32,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Cue {
    pub start: f32,
    pub end: f32,
    pub value: String,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Shot {
    pub name: String,
    pub prompt: String,
    pub negative: String,
    pub seed: u32,
    pub still: Option<PathBuf>,
    pub clip: Option<PathBuf>,
    pub source_frames: usize,
    pub frames: usize,
    pub trim: usize,
    #[serde(default = "default_fit_motion")]
    pub fit_motion: bool,
    #[serde(default)]
    pub enhanced: bool,
    pub camera: usize,
    pub zoom: f32,
    pub fade: f32,
    pub actor: Option<usize>,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub sync: bool,
    pub dialogue: String,
    pub voice: Option<PathBuf>,
    pub cues: Vec<Cue>,
    pub offset: f32,
    pub gain: f32,
    pub bed: usize,
    pub volume: f32,
    pub audio: Option<PathBuf>,
}
fn default_fit_motion() -> bool { true }
impl Shot {
    pub fn source_index(&self, frame: usize) -> usize {
        let last = self.source_frames.saturating_sub(1);
        let start = self.trim.min(last);
        let available = last - start + 1;
        if self.fit_motion && self.frames > available && self.frames > 1 {
            start + frame.min(self.frames - 1) * (available - 1) / (self.frames - 1)
        } else {
            start.saturating_add(frame).min(last)
        }
    }
}
impl Default for Shot {
    fn default() -> Self {
        Self {
            name: "New shot".into(),
            prompt: String::new(),
            negative: "blurry, low resolution, compression artifacts, flickering, jitter, warped geometry, distorted faces, inconsistent lighting, text, watermark, overexposure".into(),
            seed: 427,
            still: None,
            clip: None,
            source_frames: 0,
            frames: 96,
            trim: 0,
            fit_motion: true,
            enhanced: false,
            camera: 0,
            zoom: 0.10,
            fade: 0.,
            actor: None,
            x: 0.5,
            y: 1.,
            size: 0.8,
            sync: true,
            dialogue: String::new(),
            voice: None,
            cues: vec![],
            offset: 0.,
            gain: 1.,
            bed: 0,
            volume: 0.32,
            audio: None,
        }
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Film {
    pub version: u32,
    pub title: String,
    pub cast: Vec<Actor>,
    pub shots: Vec<Shot>,
    pub resolution: usize,
}
pub const SIZES: [(u32, u32); 3] = [(960, 540), (1280, 720), (1920, 1080)];
pub const BEDS: [&str; 5] = [
    "Silence",
    "Night wind",
    "Rainfall",
    "Tidal surf",
    "Glass harmonics",
];
pub const MOVES: [&str; 5] = ["Locked", "Push in", "Pull back", "Pan left", "Pan right"];
impl Film {
    pub fn new() -> Self {
        Self {
            version: 1,
            title: "Untitled film".into(),
            shots: vec![Shot::default()],
            cast: vec![],
            resolution: 1,
        }
    }
    pub fn demo(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir)?;
        crate::art::prepare(dir)?;
        let mut p = Self::new();
        p.title = "Beyond the ridge".into();
        p.cast.push(Actor {
            name: "Nova".into(),
            description: "A small ivory exploration robot with a dark glass visor and cyan eyes"
                .into(),
            image: dir.join("nova.png"),
            mx: 0.5,
            my: 0.385,
            width: 0.115,
        });
        p.shots=["The crossing","First contact","Afterlight"].iter().enumerate().map(|(i,n)|Shot{
            name:n.to_string(),still:Some(dir.join(format!("vista{i}.png"))),camera:[1,0,4][i],bed:[3,4,1][i],
            frames:[96,120,96][i],actor:if i==1 {Some(0)}else{None},x:0.64,size:0.78,seed:426+i as u32,
            prompt:["Slow cinematic push across a misty mountain lake, amber sun behind dark pines, light ripples",
            "A quiet alpine valley at blue hour, luminous sky, drifting clouds, cinematic wide shot",
            "A moonlit lake under a starry sky, silhouetted pine trees and distant mountains"][i].into(),
            dialogue:if i==1 {"I never knew the stars could be so close.".into()}else{String::new()},..Default::default()
        }).collect();
        Ok(p)
    }
    pub fn total(&self) -> usize {
        self.shots.iter().map(|s| s.frames).sum()
    }
    pub fn start(&self, i: usize) -> usize {
        self.shots[..i].iter().map(|s| s.frames).sum()
    }
    pub fn locate(&self, frame: usize) -> (usize, usize) {
        let mut f = frame.min(self.total() - 1);
        for (i, s) in self.shots.iter().enumerate() {
            if f < s.frames {
                return (i, f);
            }
            f -= s.frames;
        }
        unreachable!()
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 1 && !self.shots.is_empty() && self.resolution < SIZES.len(),
            "Unsupported or empty film"
        );
        for a in &self.cast {
            ensure!(
                (0.0..=1.).contains(&a.mx)
                    && (0.0..=1.).contains(&a.my)
                    && (0.0..=0.6).contains(&a.width),
                "Invalid character anchor"
            );
        }
        for s in &self.shots {
            ensure!(
                (1..=1440).contains(&s.frames)
                    && s.bed < BEDS.len()
                    && s.camera < MOVES.len()
                    && s.actor.is_none_or(|i| i < self.cast.len())
                    && s.trim <= 14400
                    && s.source_frames <= 14400
                    && (s.clip.is_none() || s.source_frames > 0),
                "Invalid shot settings"
            );
            ensure!(
                (0.0..=1.).contains(&s.zoom)
                    && (0.05..=3.).contains(&s.size)
                    && (-2.0..=3.).contains(&s.x)
                    && (-2.0..=3.).contains(&s.y)
                    && (0.0..=60.).contains(&s.offset),
                "Invalid shot position or timing"
            );
        }
        Ok(())
    }
    fn paths(&mut self) -> impl Iterator<Item = &mut PathBuf> {
        self.cast
            .iter_mut()
            .map(|a| &mut a.image)
            .chain(self.shots.iter_mut().flat_map(|s| {
                [&mut s.still, &mut s.clip, &mut s.voice, &mut s.audio]
                    .into_iter()
                    .filter_map(Option::as_mut)
            }))
    }
    pub fn collect_assets(&mut self, dir: &Path) -> Result<()> {
        self.collect_assets_with(dir, |_, _| Ok(()))
    }
    pub fn collect_assets_with(&mut self, dir: &Path, mut progress: impl FnMut(usize, usize) -> Result<()>) -> Result<()> {
        use std::collections::HashMap;
        let total = self.paths().count();
        let dir = std::path::absolute(dir)?;
        fs::create_dir(&dir)?;
        let mut copies = HashMap::<PathBuf, PathBuf>::new();
        for (done, path) in self.paths().enumerate() {
            progress(done, total)?;
            if let Some(stored) = copies.get(path) {
                *path = stored.clone();
                continue;
            }
            let dest = dir.join(format!(
                "{:03}_{}",
                copies.len(),
                path.file_name().unwrap_or_default().to_string_lossy()
            ));
            if path.is_dir() {
                fs::create_dir(&dest)?;
                for entry in fs::read_dir(&path)? {
                    progress(done, total)?;
                    let entry = entry?;
                    if entry.file_type()?.is_file()
                        && entry.path().extension().is_some_and(|x| x == "jpg")
                    {
                        fs::copy(entry.path(), dest.join(entry.file_name()))?;
                    }
                }
            } else {
                fs::copy(&path, &dest)?;
            }
            copies.insert(path.clone(), dest.clone());
            *path = dest;
        }
        progress(total, total)?;
        Ok(())
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        self.validate()?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        let parent = std::path::absolute(path)?.parent().unwrap().to_owned();
        let mut portable = self.clone();
        for asset in portable.paths() {
            if let Ok(rel) = asset.strip_prefix(&parent) {
                *asset = rel.to_owned();
            }
        }
        let bytes = serde_json::to_vec_pretty(&portable)?;
        use std::io::Write;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(tmp, path)?;
        Ok(())
    }
    pub fn load(path: &Path) -> Result<Self> {
        let parent = std::path::absolute(path)?.parent().unwrap().to_owned();
        let mut p: Self = serde_json::from_slice(&fs::read(path)?)?;
        for asset in p.paths() {
            if asset.is_relative() {
                *asset = parent.join(&asset);
            }
        }
        p.validate()?;
        Ok(p)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retiming_spreads_motion_over_dialogue() {
        let s = Shot { source_frames: 50, frames: 124, trim: 0, ..Default::default() };
        assert_eq!(s.source_index(0), 0);
        assert_eq!(s.source_index(62), 24);
        assert_eq!(s.source_index(123), 49);
        let s = Shot { fit_motion: false, ..s };
        assert_eq!(s.source_index(62), 49);
    }
    #[test]
    fn cuts() {
        let mut p = Film::new();
        p.shots.push(Shot::default());
        assert_eq!(p.locate(95), (0, 95));
        assert_eq!(p.locate(96), (1, 0));
        assert_eq!(p.locate(300), (1, 95));
    }
    #[test]
    fn rejects_bad_projects() {
        let mut p = Film::new();
        p.shots[0].actor = Some(1);
        assert!(p.validate().is_err());
        p.shots.clear();
        assert!(p.validate().is_err());
    }
    #[test]
    fn round_trip() {
        let p = Film::new();
        assert_eq!(
            p,
            serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap()
        );
    }
}
