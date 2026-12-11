#![windows_subsystem = "windows"]
mod art;
mod engine;
mod platform;
mod project;
mod render;
mod sound;
mod ui;
use anyhow::Result;
use engine::*;
use project::*;
use std::{
    fs,
    path::PathBuf,
    sync::{atomic::AtomicBool, mpsc, Arc},
};
fn verify(e: Engine, dir: PathBuf, mode: &str) -> Result<()> {
    fs::create_dir_all(&dir)?;
    let dir = std::path::absolute(dir)?;
    let mut p = Film::demo(&dir.join("assets"))?;
    let (tx, rx) = mpsc::channel();
    let job = e.job(Arc::new(AtomicBool::new(false)), tx)?;
    let path = dir.join("progress.log");
    let progress = std::thread::spawn(move || {
        for msg in rx {
            let _ = fs::write(&path, msg);
        }
    });
    let s = &mut p.shots[1];
    speech(
        &e,
        &job,
        s,
        Some(&e.runtime.join("ljspeech.onnx")),
        None,
        1.,
    )?;
    anyhow::ensure!(!s.cues.is_empty(), "No mouth animation");
    if mode == "--image-test" || mode == "--text-test" || mode == "--showcase" {
        let cfg = Video {
            mode: usize::from(mode != "--text-test"),
            ..Default::default()
        };
        let path = Wan.generate(&e, &job, &p, 0, &cfg)?;
        import_video(&e, &job, &path, &mut p.shots[0])?;
        anyhow::ensure!(p.shots[0].frames >= 24, "Missing generated frames");
    }
    if mode == "--showcase" {
        p.shots[2].audio=Some(sound::generate(&e,&job,"Warm ambient synth pad, peaceful cinematic instrumental, soft bell harmonies, no drums",412,false,5.5)?);
        p.shots[2].volume = 0.7;
    }
    p.collect_assets(&dir.join("media"))?;
    p.save(&dir.join("Example.kine"))?;
    let loaded = Film::load(&dir.join("Example.kine"))?;
    anyhow::ensure!(loaded == p, "Project changed on reload");
    render::export(&e, &job, &p, &dir.join("Example.mp4"))?;
    drop(job);
    let _ = progress.join();
    Ok(())
}
fn verify_package(e: Engine, dir: PathBuf) -> Result<()> {
    use anyhow::{ensure, Context};
    let example = e.runtime.parent().context("Missing package root")?.join("Example");
    let root = example.canonicalize().context("Bundled example is missing")?;
    let film = Film::load(&example.join("Example.kine"))?;
    // Refuse links back to the developer's original workspace.
    for asset in film.cast.iter().map(|a| &a.image).chain(
        film.shots.iter().flat_map(|s| {
            [&s.still, &s.clip, &s.voice, &s.audio].into_iter().flatten()
        }),
    ) {
        let path = asset.canonicalize()
            .with_context(|| format!("Missing bundled media: {}", asset.display()))?;
        ensure!(path.starts_with(&root), "External example media: {}", asset.display());
    }
    ensure!(film.shots.iter().any(|s| s.clip.is_some()), "Missing showcase video");
    ensure!(film.shots.iter().any(|s| s.voice.is_some() && !s.cues.is_empty()),
        "Missing showcase speech or lip sync");
    ensure!(film.shots.iter().any(|s| s.audio.is_some()), "Missing showcase soundtrack");
    let (tx, rx) = mpsc::channel();
    let job = e.job(Arc::new(AtomicBool::new(false)), tx)?;
    let path = dir.join("progress.log");
    let progress = std::thread::spawn(move || {
        for msg in rx {
            let _ = fs::write(&path, msg);
        }
    });
    let result = render::export(&e, &job, &film, &dir.join("Example.mp4"));
    drop(job);
    let _ = progress.join();
    result
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.len() == 3
        && ["--verify", "--text-test", "--image-test", "--showcase", "--verify-package"]
            .contains(&args[1].as_str())
    {
        let dir = PathBuf::from(&args[2]);
        let r = fs::create_dir_all(&dir)
            .map_err(anyhow::Error::from)
            .and_then(|_| Engine::discover())
            .and_then(|e| {
                if args[1] == "--verify-package" {
                    verify_package(e, std::path::absolute(&dir)?)
                } else {
                    verify(e, dir.clone(), &args[1])
                }
            });
        let _ = fs::write(dir.join("result.log"), format!("{r:?}"));
        if r.is_err() {
            std::process::exit(1)
        }
        return;
    }
    if let Err(err) = Engine::discover().and_then(ui::launch) {
        let _ = fs::write("kinethera-error.log", format!("{err:#}"));
    }
}
