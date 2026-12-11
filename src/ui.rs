use crate::{
    engine::*,
    platform::{choose, play, stop},
    project::*,
    render::{self, Scene},
};
use anyhow::{Context, Result};
use eframe::egui::{self as eg, *};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

const BASE: Color32 = Color32::from_rgb(15, 17, 22);
const PANEL: Color32 = Color32::from_rgb(23, 26, 33);
const BOX: Color32 = Color32::from_rgb(34, 38, 48);
const EDGE: Color32 = Color32::from_rgb(49, 54, 66);
const SUB: Color32 = Color32::from_rgb(157, 166, 185);
const INK: Color32 = Color32::from_rgb(235, 239, 246);
const MINT: Color32 = Color32::from_rgb(104, 228, 192);
const VIOLET: Color32 = Color32::from_rgb(176, 151, 249);
const GOLD: Color32 = Color32::from_rgb(240, 176, 109);
const PINK: Color32 = Color32::from_rgb(246, 125, 139);
fn install_font_fallback(ctx: &eg::Context) {
    // Load an existing Windows font locally; no bundled fonts or downloads.
    let Some(root) = std::env::var_os("WINDIR").or_else(|| std::env::var_os("SystemRoot")) else {
        return;
    };
    let dir = PathBuf::from(root).join("Fonts");
    let mut fonts = FontDefinitions::default();
    for name in ["msyh.ttc", "simsun.ttc", "simhei.ttf", "Deng.ttf", "msjh.ttc"] {
        if let Ok(bytes) = std::fs::read(dir.join(name)) {
            // Ignore empty or obviously invalid font files.
            if bytes.len() < 12 || !matches!(&bytes[..4], b"ttcf" | b"\x00\x01\x00\x00" | b"OTTO") {
                continue;
            }
            let key = "windows-cjk-fallback".to_owned();
            fonts.font_data.insert(key.clone(), Arc::new(FontData::from_owned(bytes)));
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                fonts.families.entry(family).or_default().push(key.clone());
            }
            ctx.set_fonts(fonts);
            break;
        }
    }
}
fn skin(ctx: &eg::Context) {
    let mut s = Style {
        visuals: Visuals::dark(),
        ..Style::default()
    };
    let v = &mut s.visuals;
    v.panel_fill = PANEL;
    v.window_fill = PANEL;
    v.extreme_bg_color = BASE;
    v.faint_bg_color = BOX;
    v.widgets.noninteractive.fg_stroke.color = INK;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, EDGE);
    v.widgets.inactive.bg_fill = BOX;
    v.widgets.inactive.weak_bg_fill = BOX;
    v.widgets.inactive.fg_stroke.color = INK;
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(53, 61, 73);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, MINT);
    v.selection.bg_fill = Color32::from_rgb(34, 73, 68);
    v.selection.stroke = Stroke::new(1.0_f32, MINT);
    v.hyperlink_color = MINT;
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = 6.into();
    }
    s.spacing.item_spacing = vec2(7., 8.);
    s.spacing.button_padding = vec2(10., 6.);
    s.spacing.interact_size.y = 26.;
    s.spacing.slider_width = 131.;
    s.text_styles
        .insert(TextStyle::Body, FontId::proportional(14.));
    s.text_styles
        .insert(TextStyle::Button, FontId::proportional(13.));
    ctx.set_style(s);
}
fn frame(color: Color32, margin: i8) -> Frame {
    Frame::new().fill(color).inner_margin(margin)
}
fn label(ui: &mut Ui, name: &str) {
    ui.label(RichText::new(name).color(SUB).size(12.));
}
fn section(ui: &mut Ui, name: &str) {
    ui.add_space(4.);
    ui.label(RichText::new(name).size(15.).strong());
}
fn action(ui: &mut Ui, name: &str) -> bool {
    ui.add_sized(
        [ui.available_width(), 34.],
        Button::new(RichText::new(name).strong().color(BASE)).fill(MINT),
    )
    .clicked()
}
fn tab(ui: &mut Ui, selected: bool, t: &str) -> bool {
    ui.add(
        Button::new(
            RichText::new(t)
                .color(if selected { MINT } else { SUB })
                .strong(),
        )
        .fill(if selected {
            Color32::from_rgb(32, 57, 55)
        } else {
            PANEL
        }),
    )
    .clicked()
}
fn time(f: usize) -> String {
    format!("{:02}:{:02}:{:02}", f / 1440, (f / 24) % 60, f % 24)
}
fn duration_text(seconds: f64) -> String {
    let seconds = seconds.max(0.0).ceil() as u64;
    if seconds >= 3600 {
        format!("{}h {:02}m {:02}s", seconds / 3600, (seconds / 60) % 60, seconds % 60)
    } else {
        format!("{}m {:02}s", seconds / 60, seconds % 60)
    }
}
fn texture(ctx: &eg::Context, name: &str, img: &image::RgbImage) -> TextureHandle {
    ctx.load_texture(
        name,
        ColorImage::from_rgb([img.width() as usize, img.height() as usize], img.as_raw()),
        TextureOptions::LINEAR,
    )
}
fn clipped(s: &str, n: usize) -> String {
    if s.chars().count() > n {
        format!("{}…", s.chars().take(n).collect::<String>())
    } else {
        s.into()
    }
}
fn historical_decode_eta(estimate: DecodeEstimate, elapsed: Duration) -> String {
    let remaining = estimate.seconds - elapsed.as_secs_f64();
    if remaining > 0.0 {
        format!("~{} remaining (historical decode + finalization, {} run(s))", duration_text(remaining), estimate.samples)
    } else {
        "Historical estimate exceeded; waiting for measurable progress".into()
    }
}
enum Done {
    Shot(Box<Shot>),
    Export(PathBuf),
}
struct Running {
    rx: Receiver<Result<Done>>,
    status: Receiver<String>,
    cancel: Arc<AtomicBool>,
    start: Instant,
    title: &'static str,
    progress: Option<(StageProgress, Instant)>,
    decode_estimate: Option<DecodeEstimate>,
    stage_start: Instant,
    stage: String,
}
struct Thumb {
    shot: Shot,
    actor: Option<Actor>,
    tex: TextureHandle,
}
struct Studio {
    e: Engine,
    p: Film,
    path: Option<PathBuf>,
    idx: usize,
    pos: usize,
    tab: usize,
    video: Video,
    voices: Vec<PathBuf>,
    audio_prompt: String,
    voice: usize,
    speed: f32,
    scene: Option<Scene>,
    preview: Option<TextureHandle>,
    shown: Option<(usize, usize)>,
    thumbs: Vec<Option<Thumb>>,
    playing: Option<(Instant, usize)>,
    task: Option<Running>,
    message: String,
    error: bool,
    undo: Vec<Film>,
    redo: Vec<Film>,
    pending: Option<Film>,
    last_edit: Instant,
    dirty: bool,
    smoke: Option<PathBuf>,
    ticks: u32,
    question: Option<usize>,
    closing: bool,
    project_epoch: u64,
    trim_drag: Option<(usize, usize, f32)>,
}
impl Studio {
    fn new(e: Engine) -> Result<Self> {
        let smoke = std::env::args()
            .nth(1)
            .filter(|a| a == "--ui-test")
            .and_then(|_| std::env::args().nth(2))
            .map(PathBuf::from);
        let recovery = e.work.join("Recovery.kine");
        let recovered = smoke.is_none() && recovery.exists();
        let p = if recovered {
            Film::load(&recovery)?
        } else {
            e.example()?
        };
        let voices = e.voices();
        let preferred = voices
            .iter()
            .position(|p| p.file_stem().is_some_and(|v| v == "ljspeech"))
            .unwrap_or(0);
        Ok(Self {
            e,
            p,
            path: None,
            idx: 0,
            pos: 0,
            tab: 0,
            video: Default::default(),
            voices,
            voice: preferred,
            audio_prompt: "Warm ambient synth, soft bells and a slow cinematic pulse".into(),
            speed: 1.,
            scene: None,
            preview: None,
            shown: None,
            thumbs: vec![],
            playing: None,
            task: None,
            message: if recovered {
                "Restored local session"
            } else {
                "Ready"
            }
            .into(),
            error: false,
            undo: vec![],
            redo: vec![],
            pending: None,
            last_edit: Instant::now(),
            dirty: false,
            smoke,
            ticks: 0,
            question: None,
            closing: false,
            project_epoch: 0,
            trim_drag: None,
        })
    }
    fn report(&mut self, msg: impl Into<String>) {
        self.message = msg.into();
        self.error = false;
    }
    fn fail(&mut self, err: anyhow::Error) {
        self.error = true;
        self.message = format!("{err:#}");
    }
    fn halt(&mut self) {
        if self.playing.take().is_some() {
            stop();
        }
    }
    fn seek(&mut self, f: usize) {
        self.halt();
        self.pos = f.min(self.p.total() - 1);
        self.idx = self.p.locate(self.pos).0;
    }
    fn select(&mut self, i: usize) {
        self.seek(self.p.start(i.min(self.p.shots.len() - 1)));
    }
    fn toggle(&mut self) {
        if self.playing.is_some() {
            self.halt();
            return;
        }
        if self.pos + 1 >= self.p.total() {
            self.seek(0);
        }
        let wav = self
            .e
            .work
            .join(format!("preview-{}.wav", std::process::id()));
        match render::mix(&self.p, self.pos, &wav) {
            Ok(()) => {
                if !play(&wav) {
                    self.report("Audio device unavailable");
                }
                self.playing = Some((Instant::now(), self.pos));
            }
            Err(err) => self.fail(err),
        }
    }
    fn launch(&mut self, title: &'static str, f: impl FnOnce(&Engine, &Job) -> Result<Done> + Send + 'static) {
        self.halt();
        let (tx, rx) = mpsc::channel();
        let (log, status) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let e = self.e.clone();
        let c = cancel.clone();
        thread::spawn(move || {
            let _ = tx.send(e.job(c, log).and_then(|j| f(&e, &j)));
        });
        self.task = Some(Running {
            rx,
            status,
            cancel,
            start: Instant::now(),
            title,
            progress: None,
            decode_estimate: None,
            stage_start: Instant::now(),
            stage: "Starting".into(),
        });
        self.report("Starting");
    }
    fn poll(&mut self, ctx: &eg::Context) {
        if let Some(t) = &mut self.task {
            ctx.request_repaint_after(Duration::from_millis(120));
            for msg in t.status.try_iter() {
                if let Some(estimate) = DecodeEstimate::from_status(&msg) {
                    t.decode_estimate = Some(estimate);
                    continue;
                }
                if let Some(p) = StageProgress::from_status(&msg) {
                    if t.stage != p.stage {
                        t.decode_estimate = None;
                        t.stage_start = Instant::now();
                        t.stage = p.stage.clone();
                    }
                    self.message = format!("{} / {:.0}%", p.stage, 100.0 * p.done as f64 / p.total as f64);
                    t.progress = Some((p, Instant::now()));
                } else {
                    if t.stage != msg {
                        t.stage_start = Instant::now();
                        t.stage = msg.clone();
                    }
                    t.progress = None;
                    t.decode_estimate = None;
                    self.message = msg;
                }
            }
            let result = match t.rx.try_recv() {
                Ok(r) => r,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => Err(anyhow::anyhow!("Worker stopped")),
            };
            let elapsed = duration_text(t.start.elapsed().as_secs_f64());
            let title = t.title;
            self.task = None;
            match result {
                Ok(Done::Shot(s)) => {
                    self.p.shots[self.idx] = *s;
                    self.select(self.idx);
                    self.report(format!("{title} complete in {elapsed} / Space to play"));
                }
                Ok(Done::Export(p)) => self.report(format!("{title} complete in {elapsed} / {}", p.display())),
                Err(err) => self.fail(err),
            }
        }
    }
    fn save(&mut self, copy: bool) {
        let Some(path) = self
            .path
            .clone()
            .filter(|_| !copy)
            .or_else(|| choose("film", true))
        else {
            return;
        };
        match self.p.save(&path) {
            Ok(()) => {
                self.report(format!("Saved   {}", path.display()));
                self.path = Some(path);
                self.dirty = false;
            }
            Err(err) => self.fail(err),
        }
    }
    fn commit_edit(&mut self) {
        if let Some(old) = self.pending.take() {
            if old != self.p {
                self.undo.push(old);
                if self.undo.len() > 48 {
                    self.undo.remove(0);
                }
                self.redo.clear();
            }
            self.recover();
        }
    }
    fn recover(&mut self) {
        if self.smoke.is_none() {
            if let Err(err) = self.p.save(&self.e.work.join("Recovery.kine")) {
                self.fail(err);
            }
        }
    }
    fn history(&mut self, back: bool) {
        self.commit_edit();
        let (from, to) = if back {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        if let Some(other) = from.pop() {
            to.push(std::mem::replace(&mut self.p, other));
            self.select(self.idx);
            self.dirty = true;
            self.recover();
        }
    }
    fn switch(&mut self, what: usize) {
        if self.dirty {
            self.question = Some(what);
            return;
        }
        self.switch_to(what);
    }
    fn switch_to(&mut self, what: usize) {
        if what == 3 {
            self.dirty = false;
            self.closing = true;
            return;
        }
        let path = if what == 1 {
            let Some(p) = choose("film", false) else {
                return;
            };
            Some(p)
        } else {
            None
        };
        let result = match &path {
            Some(p) => Film::load(p),
            None if what == 2 => self.e.example(),
            None => Ok(Film::new()),
        };
        match result {
            Ok(p) => {
                self.project_epoch += 1;
                self.dirty = false;
                self.p = p;
                self.path = path;
                self.select(0);
                self.undo.clear();
                self.redo.clear();
                self.pending = None;
                self.recover();
                self.report("Ready");
            }
            Err(err) => self.fail(err),
        }
    }
    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(27., 28.), Sense::hover());
            let paint = ui.painter();
            for (x, y, h) in [(2., 4., 20.), (10., 0., 15.), (18., 10., 16.)] {
                paint.rect_filled(
                    Rect::from_min_size(r.min + vec2(x, y), vec2(5., h)),
                    2.,
                    MINT,
                );
            }
            ui.label(RichText::new("Kinethera").strong().size(19.));
            ui.add_space(10.);
            ui.menu_button("File", |ui| {
                for (i, n) in ["New film", "Open project…", "Open example"]
                    .iter()
                    .enumerate()
                {
                    if ui.button(*n).clicked() {
                        ui.close_menu();
                        self.switch(i);
                    }
                }
                if ui.button("Collect project and media…").clicked() {
                    ui.close_menu();
                    if let Some(path) = choose("film", true) {
                        let dir = path.with_file_name(format!(
                            "{} media {}",
                            path.file_stem().unwrap_or_default().to_string_lossy(),
                            std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_millis()
                        ));
                        let mut p = self.p.clone();
                        self.launch("Collect project media", move |_, j| {
                            j.status("Collecting project media");
                            let started = Instant::now();
                            let mut reported = None;
                            p.collect_assets_with(&dir, |done, total| {
                                j.check()?;
                                if reported != Some(done) {
                                    j.progress("Collecting media", done, total, "assets", started.elapsed());
                                    reported = Some(done);
                                }
                                Ok(())
                            })?;
                            j.status("Saving collected project");
                            p.save(&path)?;
                            Ok(Done::Export(path))
                        });
                    }
                }
                if ui.button("Save as…").clicked() {
                    ui.close_menu();
                    self.save(true);
                }
            });
            if ui.button("Save").on_hover_text("Ctrl + S").clicked() {
                self.save(false);
            }
            if ui
                .add_enabled(
                    !self.undo.is_empty() || self.pending.is_some(),
                    Button::new("Undo"),
                )
                .clicked()
            {
                self.history(true);
            }
            if ui
                .add_enabled(!self.redo.is_empty(), Button::new("Redo"))
                .clicked()
            {
                self.history(false);
            }
            ui.add_space(8.);
            ui.separator();
            ui.add_space(8.);
            ui.add(
                TextEdit::singleline(&mut self.p.title)
                    .desired_width((ui.available_width() - 270.).clamp(95., 320.))
                    .frame(false)
                    .font(FontId::proportional(15.)),
            );
            if self.dirty {
                ui.colored_label(GOLD, "•");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_sized(
                        [114., 32.],
                        Button::new(RichText::new("Export film").strong().color(BASE)).fill(MINT),
                    )
                    .clicked()
                {
                    self.tab = 3;
                }
                ui.colored_label(SUB, "24 fps");
                ui.colored_label(SUB, format!("{}p", SIZES[self.p.resolution].1));
            });
        });
    }
    fn thumbnail(&mut self, ctx: &eg::Context, i: usize) -> Option<TextureId> {
        self.thumbs.resize_with(self.p.shots.len(), || None);
        let s = &self.p.shots[i];
        let a = s.actor.map(|k| self.p.cast[k].clone());
        if self.thumbs[i]
            .as_ref()
            .is_none_or(|t| t.shot != *s || t.actor != a)
        {
            let img = Scene::load(&self.p, s)
                .and_then(|mut scene| scene.frame(s.frames / 2, 288, 162))
                .ok()?;
            self.thumbs[i] = Some(Thumb {
                shot: s.clone(),
                actor: a,
                tex: texture(ctx, "shot", &img),
            });
        }
        Some(self.thumbs[i].as_ref()?.tex.id())
    }
    fn board(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Storyboard").size(16.).strong());
            ui.colored_label(SUB, format!("{:02}", self.p.shots.len()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("+ Shot").clicked() {
                    let at = self.idx + 1;
                    self.p.shots.insert(at, Shot { fade: 0.20, ..Default::default() });
                    self.select(at);
                }
            });
        });
        ui.separator();
        let height = ui.available_height() - 42.;
        ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for i in 0..self.p.shots.len() {
                    let w = ui.available_width() - 6.;
                    let h = w * 9. / 16.;
                    let (rect, response) = ui.allocate_exact_size(vec2(w, h + 34.), Sense::click());
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    if response.clicked() {
                        self.select(i);
                    }
                    let tex = self.thumbnail(ui.ctx(), i);
                    let s = &self.p.shots[i];
                    let p = ui.painter();
                    p.rect_filled(
                        rect,
                        7.,
                        if self.idx == i {
                            Color32::from_rgb(32, 56, 56)
                        } else {
                            BOX
                        },
                    );
                    let photo = Rect::from_min_size(rect.min + vec2(3., 3.), vec2(w - 6., h - 3.));
                    if let Some(t) = tex {
                        p.image(
                            t,
                            photo,
                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                            Color32::WHITE,
                        );
                    }
                    if self.idx == i || response.hovered() {
                        p.rect_stroke(
                            rect,
                            7.,
                            Stroke::new(1.5_f32, if self.idx == i { MINT } else { SUB }),
                            StrokeKind::Inside,
                        );
                    }
                    let tag = Rect::from_min_size(photo.min + vec2(6., 6.), vec2(28., 20.));
                    p.rect_filled(tag, 4., Color32::from_black_alpha(178));
                    p.text(
                        tag.center(),
                        Align2::CENTER_CENTER,
                        format!("{:02}", i + 1),
                        FontId::monospace(12.),
                        INK,
                    );
                    p.text(
                        rect.left_bottom() + vec2(10., -17.),
                        Align2::LEFT_CENTER,
                        clipped(&s.name, 19),
                        FontId::proportional(13.),
                        INK,
                    );
                    p.text(
                        rect.right_bottom() - vec2(9., 17.),
                        Align2::RIGHT_CENTER,
                        format!("{:.1}s", s.frames as f32 / 24.),
                        FontId::monospace(11.),
                        SUB,
                    );
                }
            });
        ui.horizontal(|ui| {
            let i = self.idx;
            let n = self.p.shots.len();
            if ui
                .add_enabled(i > 0, Button::new("<"))
                .on_hover_text("Move earlier")
                .clicked()
            {
                self.p.shots.swap(i, i - 1);
                self.select(i - 1);
            }
            if ui
                .add_enabled(i + 1 < n, Button::new(">"))
                .on_hover_text("Move later")
                .clicked()
            {
                self.p.shots.swap(i, i + 1);
                self.select(i + 1);
            }
            if ui.button("Copy").on_hover_text("Duplicate shot").clicked() {
                self.p.shots.insert(i + 1, self.p.shots[i].clone());
                self.select(i + 1);
            }
            if ui.add_enabled(n > 1, Button::new("Delete")).clicked() {
                self.p.shots.remove(i);
                self.select(i);
            }
        });
    }

    fn inspector(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Inspector").size(16.).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.colored_label(SUB, format!("SHOT {:02}", self.idx + 1));
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            for (i, t) in ["Create", "Scene", "Audio", "Export"].iter().enumerate() {
                if tab(ui, self.tab == i, t) {
                    self.tab = i;
                }
            }
        });
        ui.separator();
        ScrollArea::vertical()
            .id_salt("inspector")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width() - 1.);
                match self.tab {
                    0 => self.generation(ui),
                    1 => self.composition(ui),
                    2 => self.audio_panel(ui),
                    _ => self.output(ui),
                }
            });
    }
    fn generation(&mut self, ui: &mut Ui) {
        section(ui, "Video generation");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.video.mode, 0, "From text");
            ui.selectable_value(&mut self.video.mode, 1, "From image");
        });
        let s = &mut self.p.shots[self.idx];
        label(ui, "Prompt");
        ui.add(
            TextEdit::multiline(&mut s.prompt)
                .desired_width(f32::INFINITY)
                .desired_rows(4)
                .hint_text("Describe the subject, action, camera and light"),
        );
        if self.video.mode == 1 {
            if ui.button("Choose reference image…").clicked() {
                if let Some(path) = choose("image", false) {
                    s.still = Some(path);
                }
            }
            label(
                ui,
                &s.still
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|v| v.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "No reference selected".into()),
            );
        }
        ui.collapsing("Negative prompt", |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Wan negative prompt (English)").on_hover_text("English translation of the official Wan negative prompt").clicked() {
                    s.negative = WAN_NEGATIVE_EN.into();
                }
                if ui.small_button("Official Chinese").on_hover_text("Original Wan prompt, unchanged. Chinese display requires an installed CJK font.").clicked() {
                    s.negative = WAN_NEGATIVE_ZH.into();
                }
            });
            ui.add(
                TextEdit::multiline(&mut s.negative)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
        });
        ui.separator();
        section(ui, "Inference");
        ui.horizontal(|ui| {
            ui.colored_label(MINT, "•");
            ui.label("Wan 2.2 TI2V");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.colored_label(SUB, format!("5B / {}", WAN_MODELS[self.video.model].0));
            });
        });
        ui.horizontal_wrapped(|ui| {
            for (i, name) in ["Draft", "Balanced", "Cinema", "Backend reference", "720p reference"].iter().enumerate() {
                if ui.small_button(*name).clicked() {
                    self.video.profile(i);
                }
            }
        });
        ComboBox::from_label("Resolution")
            .selected_text(format!(
                "{} × {}",
                GEN_SIZES[self.video.quality].0, GEN_SIZES[self.video.quality].1
            ))
            .show_ui(ui, |ui| {
                for (i, (w, h)) in GEN_SIZES.iter().enumerate() {
                    ui.selectable_value(&mut self.video.quality, i, format!("{w} × {h}"));
                }
            });
        ComboBox::from_label("Diffusion weights")
            .selected_text(WAN_MODELS[self.video.model].0)
            .show_ui(ui, |ui| {
                for (i, (name, path)) in WAN_MODELS.iter().enumerate() {
                    ui.add_enabled_ui(self.e.runtime.join(path).is_file(), |ui| {
                        ui.selectable_value(&mut self.video.model, i, *name);
                    });
                }
            });
        ComboBox::from_label("Text encoder")
            .selected_text(WAN_ENCODERS[self.video.encoder].0)
            .show_ui(ui, |ui| {
                for (i, (name, path)) in WAN_ENCODERS.iter().enumerate() {
                    ui.add_enabled_ui(self.e.runtime.join(path).is_file(), |ui| {
                        ui.selectable_value(&mut self.video.encoder, i, *name);
                    });
                }
            });
        ui.horizontal(|ui| {
            ui.label("Length");
            ComboBox::from_id_salt("genlength")
                .selected_text(format!("{} frames", self.video.frames))
                .show_ui(ui, |ui| {
                    let fps = self.video.native_fps as f32;
                    for n in WAN_LENGTHS {
                        ui.selectable_value(
                            &mut self.video.frames,
                            n,
                            format!("{:.1}s   /   {n} frames", n as f32 / fps),
                        );
                    }
                });
        });
        ComboBox::from_label("Source playback FPS")
            .selected_text(self.video.native_fps.to_string())
            .show_ui(ui, |ui| {
                for fps in [12, 24] {
                    ui.selectable_value(&mut self.video.native_fps, fps, fps.to_string());
                }
            });
        label(ui, "24 FPS matches Wan playback; 12 FPS slows motion for RIFE.");
        ui.add(Slider::new(&mut self.video.steps, 2..=50).text("Steps"));
        ui.collapsing("Advanced settings",|ui|{
            ui.horizontal(|ui|{ui.label("Seed");ui.add(DragValue::new(&mut s.seed));});
            ui.add(Slider::new(&mut self.video.cfg,1.0..=9.).text("Guidance"));
            ui.add(Slider::new(&mut self.video.flow_shift,1.0..=10.).text("Flow shift"));
            ComboBox::from_label("Sampler").selected_text(WAN_SAMPLERS[self.video.sampler]).show_ui(ui, |ui| {
                for (i, name) in WAN_SAMPLERS.iter().enumerate() { ui.selectable_value(&mut self.video.sampler, i, *name); }
            });
            ComboBox::from_label("Scheduler").selected_text(WAN_SCHEDULERS[self.video.scheduler]).show_ui(ui, |ui| {
                for (i, name) in WAN_SCHEDULERS.iter().enumerate() { ui.selectable_value(&mut self.video.scheduler, i, *name); }
            });
            ui.checkbox(&mut self.video.offload, "CPU weight offloading");
            ComboBox::from_label("VAE tile").selected_text(format!("{} px", self.video.vae_tile)).show_ui(ui, |ui| {
                for n in [128, 256, 512] { ui.selectable_value(&mut self.video.vae_tile, n, format!("{n} px")); }
            });
            ui.checkbox(&mut self.video.temporal_tiling, "Temporal VAE tiling");
            label(ui, "Advanced sampler and tile settings are experimental.");
            ui.add(Slider::new(&mut self.video.budget,3.0..=7.).text("GiB VRAM"));
            ui.checkbox(&mut self.video.cpu,"Use CPU only");
            ui.checkbox(&mut self.video.include_actor,"Condition on the selected character").on_hover_text("Adds the character description. Image mode also includes its portrait in the reference frame.");
        });
        ui.checkbox(&mut self.video.auto_extend, "AI extend to match dialogue")
            .on_hover_text("Additional Wan segments are generated from the previous final frame. This can be slow.");
        if !self.e.rife_ready() || self.video.native_fps == FPS { self.video.interpolate = false; }
        if !self.e.upscale_ready() || self.video.cpu { self.video.upscale = false; }
        ui.add_enabled_ui(self.e.rife_ready() && self.video.native_fps == 12, |ui| {
            ui.checkbox(&mut self.video.interpolate, "RIFE motion interpolation");
        });
        ui.add_enabled_ui(self.e.upscale_ready() && !self.video.cpu, |ui| {
            ui.checkbox(&mut self.video.upscale, "Real-ESRGAN super resolution");
        });
        if !self.e.rife_ready() || !self.e.upscale_ready() {
            label(ui, "Optional AI enhancement: run setup-quality.ps1.");
        }
        if !self.e.ready() {
            ui.colored_label(GOLD, "Missing model files. Run setup.ps1.");
        }
        if action(ui, "Generate take") {
            let p = self.p.clone();
            let i = self.idx;
            let v = self.video.clone();
            self.launch("Generate video take", move |e, j| {
                Ok(Done::Shot(Box::new(generate_take(e, j, &p, i, &v)?)))
            });
            self.report("Preparing video generation");
        }
        if self.task.is_none() && self.p.shots[self.idx].clip.is_some() {
            if ui.button("Continue take / fill duration").clicked() {
                let p = self.p.clone();
                let mut s = p.shots[self.idx].clone();
                let v = self.video.clone();
                let available = s.source_frames.saturating_sub(s.trim);
                let target = if s.frames > available { s.frames } else { s.frames.saturating_add(v.timeline_frames()).min(1440) };
                self.launch("Continue video take", move |e, j| {
                    continue_take(e, j, &p, &mut s, &v, target)?;
                    if v.upscale { upscale_take(e, &j.subjob("enhancement")?, &mut s)?; }
                    Ok(Done::Shot(Box::new(s)))
                });
            }
            if self.task.is_none() && ui.add_enabled(self.e.upscale_ready() && !self.p.shots[self.idx].enhanced, Button::new("Upscale existing take")).clicked() {
                let mut s = self.p.shots[self.idx].clone();
                self.launch("Enhance video take", move |e, j| {
                    upscale_take(e, j, &mut s)?;
                    Ok(Done::Shot(Box::new(s)))
                });
            }
        }
        ui.add_space(4.);
        label(
            ui,
            "Inference runs locally. Each take stays in the workspace.",
        );
    }
    fn composition(&mut self, ui: &mut Ui) {
        section(ui, "Shot settings");
        let s = &mut self.p.shots[self.idx];
        ui.add(TextEdit::singleline(&mut s.name).desired_width(f32::INFINITY));
        ui.horizontal(|ui| {
            ui.label("Duration");
            ui.add(
                DragValue::new(&mut s.frames)
                    .range(1..=1440)
                    .suffix(" frames"),
            );
        });
        if s.clip.is_some() {
            ui.checkbox(&mut s.fit_motion, "Fit motion to longer shots");
            if s.frames > s.source_frames.saturating_sub(s.trim) {
                label(ui, "Picture is shorter than shot. Continue take for new motion, or fit motion to retime.");
            }
            ui.add(
                Slider::new(&mut s.trim, 0..=s.source_frames.saturating_sub(1)).text("Source in"),
            );
        }
        ui.add(Slider::new(&mut s.fade, 0.0..=2.).suffix(" s").text("Fade"));
        section(ui, "Background");
        let mut video_import = None;
        ui.horizontal(|ui| {
            if ui.button("Still image…").clicked() {
                if let Some(path) = choose("image", false) {
                    s.still = Some(path);
                    s.clip = None;
                    s.enhanced = false;
                    s.trim = 0;
                }
            }
            if ui.button("Video clip…").clicked() {
                if let Some(p) = choose("video", false) {
                    video_import = Some(p);
                }
            }
        });
        let s = &mut self.p.shots[self.idx];
        if let Some(p) = video_import {
            let mut s = s.clone();
            self.launch("Import video clip", move |e, j| {
                import_video(e, j, &p, &mut s)?;
                s.frames = s.frames.max(dialogue_frames(&s)?);
                Ok(Done::Shot(Box::new(s)))
            });
            return;
        }
        ComboBox::from_label("Camera")
            .selected_text(MOVES[s.camera])
            .show_ui(ui, |ui| {
                for (i, t) in MOVES.iter().enumerate() {
                    ui.selectable_value(&mut s.camera, i, *t);
                }
            });
        if s.camera > 0 {
            ui.add(Slider::new(&mut s.zoom, 0.0..=0.65).text("Travel"));
        }
        ui.separator();
        section(ui, "Characters");
        ComboBox::from_id_salt("cast")
            .selected_text(
                s.actor
                    .map(|i| self.p.cast[i].name.as_str())
                    .unwrap_or("No character"),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut s.actor, None, "No character");
                for (i, a) in self.p.cast.iter().enumerate() {
                    ui.selectable_value(&mut s.actor, Some(i), &a.name);
                }
            });
        if ui.button("+ Import character portrait…").clicked() {
            if let Some(image) = choose("image", false) {
                let name = image
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                s.actor = Some(self.p.cast.len());
                self.p.cast.push(Actor {
                    name,
                    description: String::new(),
                    image,
                    mx: 0.5,
                    my: 0.60,
                    width: 0.12,
                });
            }
        }
        if let Some(id) = s.actor {
            ui.add(Slider::new(&mut s.x, 0.0..=1.).text("Position X"));
            ui.add(Slider::new(&mut s.y, 0.0..=1.5).text("Position Y"));
            ui.add(Slider::new(&mut s.size, 0.05..=2.).text("Scale"));
            ui.checkbox(&mut s.sync, "Animate mouth from dialogue");
            ui.collapsing("Character profile", |ui| {
                let a = &mut self.p.cast[id];
                label(ui, "Shared across shots");
                ui.text_edit_singleline(&mut a.name);
                ui.add(
                    TextEdit::multiline(&mut a.description)
                        .desired_rows(2)
                        .hint_text("Appearance for generation"),
                );
                ui.add(Slider::new(&mut a.mx, 0.0..=1.).text("Mouth X"));
                ui.add(Slider::new(&mut a.my, 0.0..=1.).text("Mouth Y"));
                ui.add(Slider::new(&mut a.width, 0.01..=0.6).text("Mouth width"));
            });
        }
    }
    fn audio_panel(&mut self, ui: &mut Ui) {
        section(ui, "Dialogue");
        label(ui, "Piper speech synthesis");
        let s = &mut self.p.shots[self.idx];
        ui.add(
            TextEdit::multiline(&mut s.dialogue)
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .hint_text("Write a line for this shot"),
        );
        let name = |p: &PathBuf| {
            p.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        ComboBox::from_label("Voice")
            .selected_text(
                self.voices
                    .get(self.voice)
                    .map(name)
                    .unwrap_or("No voice".into()),
            )
            .show_ui(ui, |ui| {
                for (i, v) in self.voices.iter().enumerate() {
                    ui.selectable_value(&mut self.voice, i, name(v));
                }
            });
        ui.add(Slider::new(&mut self.speed, 0.65..=1.6).text("Speed"));
        if action(ui, "Synthesize and sync") {
            let mut s = self.p.shots[self.idx].clone();
            let model = self.voices.get(self.voice).cloned();
            let speed = self.speed;
            let film = self.p.clone();
            let v = self.video.clone();
            self.launch("Synthesize dialogue", move |e, j| {
                speech(e, j, &mut s, model.as_deref(), None, speed)?;
                match_dialogue(e, j, &film, &mut s, &v)?;
                Ok(Done::Shot(Box::new(s)))
            });
        }
        if ui.button("Import recorded dialogue…").clicked() {
            if let Some(p) = choose("audio", false) {
                let mut s = self.p.shots[self.idx].clone();
                let film = self.p.clone();
                let v = self.video.clone();
                self.launch("Analyze recorded dialogue", move |e, j| {
                    speech(e, j, &mut s, None, Some(&p), 1.)?;
                    match_dialogue(e, j, &film, &mut s, &v)?;
                    Ok(Done::Shot(Box::new(s)))
                });
            }
        }
        let s = &mut self.p.shots[self.idx];
        if s.voice.is_some() {
            ui.horizontal(|ui| {
                ui.colored_label(MINT, format!("{} mouth cues", s.cues.len()));
                if ui.small_button("Clear").clicked() {
                    s.voice = None;
                    s.cues.clear();
                }
            });
        }
        ui.add(
            Slider::new(&mut s.offset, 0.0..=10.)
                .suffix(" s")
                .text("Start offset"),
        );
        ui.add(Slider::new(&mut s.gain, 0.0..=2.).text("Voice level"));
        ui.separator();
        section(ui, "Sound design");
        ui.add(
            TextEdit::multiline(&mut self.audio_prompt)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text("Describe music or a sound texture"),
        );
        if ui.button("Generate sound with Riffusion").clicked() {
            let prompt = self.audio_prompt.clone();
            let mut s = self.p.shots[self.idx].clone();
            let v = self.video.clone();
            self.launch("Generate sound", move |e, j| {
                s.audio = Some(crate::sound::generate(
                    e, j, &prompt, s.seed, v.cpu, v.budget,
                )?);
                Ok(Done::Shot(Box::new(s)))
            });
        }
        let s = &mut self.p.shots[self.idx];
        ComboBox::from_label("Ambience")
            .selected_text(BEDS[s.bed])
            .show_ui(ui, |ui| {
                for (i, v) in BEDS.iter().enumerate() {
                    if ui.selectable_value(&mut s.bed, i, *v).clicked() {
                        s.audio = None;
                    }
                }
            });
        ui.add(Slider::new(&mut s.volume, 0.0..=1.).text("Bed level"));
        if let Some(path) = &s.audio {
            label(
                ui,
                &format!(
                    "Looping {}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ),
            );
            if ui.small_button("Clear imported bed").clicked() {
                s.audio = None;
            }
        }
        if ui.button("Import music or effects…").clicked() {
            if let Some(path) = choose("audio", false) {
                let mut s = self.p.shots[self.idx].clone();
                self.launch("Import music or effects", move |e, j| {
                    s.audio = Some(music_pcm(e, j, &path)?);
                    Ok(Done::Shot(Box::new(s)))
                });
            }
        }
    }
    fn output(&mut self, ui: &mut Ui) {
        section(ui, "Deliver film");
        if ui.button("Apply soft transitions to all shots").clicked() {
            for shot in &mut self.p.shots { shot.fade = 0.20; }
        }
        if ui.button("Restore hard cuts").clicked() {
            for shot in &mut self.p.shots { shot.fade = 0.; }
        }
        label(ui, "Local MP4 export");
        ui.separator();
        ComboBox::from_label("Output size")
            .selected_text(format!("{}p", SIZES[self.p.resolution].1))
            .show_ui(ui, |ui| {
                for (i, (w, h)) in SIZES.iter().enumerate() {
                    ui.selectable_value(&mut self.p.resolution, i, format!("{w} × {h}"));
                }
            });
        for (k, v) in [
            ("Video", "H.264  /  CRF 15".into()),
            ("Audio", "Stereo AAC / 192 kbps".into()),
            ("Frame rate", "24 fps".into()),
            ("Runtime", time(self.p.total())),
            ("Shots", self.p.shots.len().to_string()),
        ] {
            ui.horizontal(|ui| {
                label(ui, k);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(v);
                });
            });
        }
        ui.separator();
        if action(ui, "Export MP4…") {
            if let Some(path) = choose("export", true) {
                let p = self.p.clone();
                self.launch("Export film", move |e, j| {
                    render::export(e, j, &p, &path)?;
                    Ok(Done::Export(path))
                });
            }
        }
    }

    fn monitor(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Program monitor").strong().size(15.));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.colored_label(SUB, "16:9    /    COMPOSITE");
            });
        });
        let (w, h) = (ui.available_width(), (ui.available_height() - 46.).max(50.));
        let (outer, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        let width = (h * 16. / 9.).min(w).max(16.);
        let rect = Rect::from_center_size(outer.center(), vec2(width, width * 9. / 16.));
        ui.painter()
            .rect_filled(outer, 6., Color32::from_rgb(9, 11, 15));
        let f = self
            .pos
            .saturating_sub(self.p.start(self.idx))
            .min(self.p.shots[self.idx].frames - 1);
        let reload = self
            .scene
            .as_ref()
            .is_none_or(|sc| !sc.matches(&self.p, self.idx));
        if reload || self.shown != Some((self.idx, f)) {
            let result = (|| -> Result<_> {
                if reload {
                    self.scene = Some(Scene::load(&self.p, &self.p.shots[self.idx])?);
                }
                self.scene.as_mut().unwrap().frame(f, 768, 432)
            })();
            match result {
                Ok(img) => {
                    let data = ColorImage::from_rgb([768, 432], img.as_raw());
                    if let Some(tex) = &mut self.preview {
                        tex.set(data, TextureOptions::LINEAR);
                    } else {
                        self.preview = Some(ui.ctx().load_texture(
                            "monitor",
                            data,
                            TextureOptions::LINEAR,
                        ));
                    }
                }
                Err(err) => {
                    self.preview = None;
                    self.halt();
                    self.fail(err);
                }
            }
            self.shown = Some((self.idx, f));
        }
        if let Some(tex) = &self.preview {
            ui.painter().image(
                tex.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        } else {
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Media unavailable",
                FontId::proportional(18.),
                SUB,
            );
        }
        let label_rect = Rect::from_min_size(outer.min + vec2(10., 10.), vec2(73., 21.));
        ui.painter()
            .rect_filled(label_rect, 4., Color32::from_black_alpha(160));
        ui.painter().text(
            label_rect.center(),
            Align2::CENTER_CENTER,
            format!("SHOT  {:02}", self.idx + 1),
            FontId::monospace(11.),
            INK,
        );
        ui.horizontal(|ui| {
            if ui.button("|◀").on_hover_text("Previous shot").clicked() {
                self.select(self.idx.saturating_sub(1));
            }
            if ui
                .add_sized(
                    [64., 26.],
                    Button::new(if self.playing.is_some() {
                        "Pause"
                    } else {
                        "▶ Play"
                    }),
                )
                .clicked()
            {
                self.toggle();
            }
            if ui.button("▶|").on_hover_text("Next shot").clicked() {
                self.select(self.idx + 1);
            }
            ui.monospace(time(self.pos));
            ui.colored_label(SUB, format!("/  {}", time(self.p.total())));
        });
    }
    fn timeline(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Timeline").size(16.).strong());
            ui.colored_label(SUB, format!("{} shots", self.p.shots.len()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.colored_label(SUB, "Drag a cut to trim   /   Drag the ruler to scrub");
            });
        });
        let (rect, resp) =
            ui.allocate_exact_size(vec2(ui.available_width(), 116.), Sense::click_and_drag());
        let p = ui.painter();
        let x0 = rect.left() + 76.;
        let w = (rect.right() - x0 - 5.).max(1.);
        let top = rect.top() + 23.;
        let total = self.p.total();
        let x = |f: usize| x0 + w * (f as f32 / total as f32);
        let mut dragging = None;
        let mut end = 0;
        for (i, s) in self.p.shots.iter().enumerate() {
            end += s.frames;
            let grip = Rect::from_center_size(pos2(x(end) - 3., top + 14.), vec2(8., 28.));
            let g = ui
                .interact(grip, ui.id().with(("trim", i)), Sense::drag())
                .on_hover_cursor(CursorIcon::ResizeHorizontal)
                .on_hover_text("Drag to change shot duration");
            if g.drag_started() {
                self.trim_drag = Some((i, s.frames, total as f32 / w));
            }
            if g.dragged() {
                if let Some((ix, base, per_px)) = self.trim_drag {
                    dragging = Some((
                        ix,
                        (base as f32 + g.drag_delta().x * per_px)
                            .round()
                            .clamp(1., 1440.) as usize,
                    ));
                }
            }
            if g.drag_stopped() {
                self.trim_drag = None;
            }
        }
        if let Some((i, frames)) = dragging {
            self.p.shots[i].frames = frames;
            self.select(i);
        } else if resp.clicked() || resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                self.seek((((pos.x - x0) / w).clamp(0., 1.) * total as f32) as usize);
            }
        }
        let ticks = ((w / 90.) as usize).max(1);
        let step = (total / ticks).div_ceil(24).max(1) * 24;
        for f in (0..total).step_by(step) {
            p.text(
                pos2(x(f) + 3., rect.top() + 2.),
                Align2::LEFT_TOP,
                format!("{}:{:02}", f / 1440, (f / 24) % 60),
                FontId::monospace(11.),
                SUB,
            );
            p.line_segment(
                [pos2(x(f), top - 6.), pos2(x(f), rect.bottom())],
                Stroke::new(1.0_f32, EDGE),
            );
        }
        for (dy, t, c) in [
            (0., "Picture", MINT),
            (35., "Voice", VIOLET),
            (62., "Sound", GOLD),
        ] {
            p.text(
                pos2(rect.left() + 2., top + dy + 10.),
                Align2::LEFT_CENTER,
                t,
                FontId::proportional(12.),
                c,
            );
        }
        let mut start = 0;
        for (i, s) in self.p.shots.iter().enumerate() {
            let l = x(start);
            start += s.frames;
            let r = (x(start) - 2.).max(l + 1.);
            for (dy, h, color, active, text) in [
                (0., 29., MINT, true, format!("{:02}   {}", i + 1, s.name)),
                (35., 21., VIOLET, s.voice.is_some(), "Dialogue".into()),
                (
                    62.,
                    21.,
                    GOLD,
                    s.bed > 0 || s.audio.is_some(),
                    if s.audio.is_some() {
                        "Imported audio".into()
                    } else {
                        BEDS[s.bed].into()
                    },
                ),
            ] {
                let clip = Rect::from_min_max(pos2(l, top + dy), pos2(r, top + dy + h));
                let col = if active {
                    color.gamma_multiply(if self.idx == i { 0.34 } else { 0.20 })
                } else {
                    BOX
                };
                p.rect_filled(clip, 4., col);
                if active {
                    p.rect_filled(Rect::from_min_size(clip.min, vec2(3., h)), 1., color);
                    let pc = p.with_clip_rect(clip.shrink(2.));
                    pc.text(
                        clip.left_center() + vec2(8., 0.),
                        Align2::LEFT_CENTER,
                        text,
                        FontId::proportional(12.),
                        INK,
                    );
                }
            }
        }
        let cursor = x(self.pos);
        p.line_segment(
            [pos2(cursor, top - 10.), pos2(cursor, rect.bottom() - 4.)],
            Stroke::new(1.6_f32, MINT),
        );
        p.add(Shape::convex_polygon(
            vec![
                pos2(cursor - 5., top - 14.),
                pos2(cursor + 5., top - 14.),
                pos2(cursor, top - 7.),
            ],
            MINT,
            Stroke::NONE,
        ));
    }
}
impl eframe::App for Studio {
    fn update(&mut self, ctx: &eg::Context, _: &mut eframe::Frame) {
        self.ticks += 1;
        let before = self.p.clone();
        let epoch = self.project_epoch;
        let old_path = self.path.clone();
        let history_len = self.undo.len();
        let old_redo = self.redo.len();
        self.poll(ctx);
        if self.closing {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else if ctx.input(|i| i.viewport().close_requested())
            && (self.task.is_some() || self.dirty)
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if self.task.is_some() {
                self.report("Cancel the current job before closing.");
            } else {
                self.question = Some(3);
            }
        }
        if let Some((t, start)) = self.playing {
            let f = start + (t.elapsed().as_secs_f64() * FPS as f64) as usize;
            self.pos = f.min(self.p.total() - 1);
            self.idx = self.p.locate(self.pos).0;
            if f >= self.p.total() {
                self.halt();
            } else {
                ctx.request_repaint_after(Duration::from_millis(15));
            }
        }
        let enabled = self.task.is_none() && self.question.is_none();
        if enabled {
            if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::S)) {
                self.save(false);
            }
            if !ctx.wants_keyboard_input() {
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Space)) {
                    self.toggle();
                }
                if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Z)) {
                    self.history(true);
                }
                if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Y)) {
                    self.history(false);
                }
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowRight)) {
                    self.seek(self.pos + 1);
                }
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowLeft)) {
                    self.seek(self.pos.saturating_sub(1));
                }
            }
        }
        TopBottomPanel::top("appbar")
            .exact_height(53.)
            .frame(frame(PANEL, 10))
            .show(ctx, |ui| {
                ui.add_enabled_ui(enabled, |ui| self.toolbar(ui));
            });
        TopBottomPanel::bottom("footer")
            .exact_height(32.)
            .frame(frame(BASE, 4))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(9.);
                    let color = if self.error { PINK } else { MINT };
                    ui.colored_label(color, "•");
                    let n = (ui.available_width() / 8.) as usize;
                    ui.label(
                        RichText::new(clipped(&self.message, n.saturating_sub(34)))
                            .size(12.)
                            .color(if self.error { PINK } else { SUB }),
                    )
                    .on_hover_text(&self.message);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(t) = &self.task {
                            if ui.small_button("Cancel job").clicked() {
                                t.cancel.store(true, Ordering::Relaxed);
                            }
                            ui.monospace(format!("{}s", t.start.elapsed().as_secs()));
                            ui.spinner();
                        } else {
                            ui.colored_label(SUB, "LOCAL STUDIO");
                            ui.add_space(8.);
                        }
                    });
                });
            });
        TopBottomPanel::bottom("sequence")
            .exact_height(171.)
            .frame(frame(PANEL, 12))
            .show(ctx, |ui| {
                ui.add_enabled_ui(enabled, |ui| self.timeline(ui));
            });
        SidePanel::left("library")
            .resizable(true)
            .default_width(202.)
            .width_range(180.0..=285.)
            .frame(frame(PANEL, 12))
            .show(ctx, |ui| {
                ui.add_enabled_ui(enabled, |ui| self.board(ui));
            });
        SidePanel::right("inspector")
            .resizable(true)
            .default_width(294.)
            .width_range(270.0..=394.)
            .frame(frame(PANEL, 13))
            .show(ctx, |ui| {
                ui.add_enabled_ui(enabled, |ui| self.inspector(ui));
            });
        CentralPanel::default()
            .frame(frame(BASE, 14))
            .show(ctx, |ui| {
                ui.add_enabled_ui(enabled, |ui| self.monitor(ui));
            });
        if let Some(t) = &self.task {
            Window::new(t.title)
                .id(Id::new("background_job_progress"))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .default_width(420.)
                .show(ctx, |ui| {
                    ui.set_min_width(390.);
                    let cancelled = t.cancel.load(Ordering::Relaxed);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(if cancelled { "Cancelling..." } else { self.message.as_str() }).strong());
                    });
                    ui.add_space(6.);
                    if let Some((p, observed)) = &t.progress {
                        let ratio = p.done as f32 / p.total as f32;
                        ui.add(ProgressBar::new(ratio).fill(MINT).show_percentage());
                        match p.unit.as_str() {
                            "‰" => { ui.label(format!("{:.1}% analyzed", p.done as f64 / 10.0)); }
                            "centiseconds" => {
                                ui.label(format!("{:.2} / {:.2} s of media", p.done as f64 / 100.0, p.total as f64 / 100.0));
                            }
                            "samples" => {
                                ui.label(format!("{:.1} / {:.1} s of audio", p.done as f64 / RATE as f64, p.total as f64 / RATE as f64));
                            }
                            _ => { ui.label(format!("{} / {} {}", p.done, p.total, p.unit)); }
                        }
                        if p.unit == "steps" && p.seconds_per_unit > 0.0 {
                            ui.label(format!("{:.2} s/step", p.seconds_per_unit));
                        } else if p.unit == "tiles" && p.seconds_per_unit > 0.0 {
                            ui.label(format!("{:.2} s/tile (mean)", p.seconds_per_unit));
                        } else if p.unit == "frames" && p.seconds_per_unit > 0.0 {
                            ui.label(format!("{:.1} frames/s", 1.0 / p.seconds_per_unit));
                        }
                        let remaining = p.remaining() - observed.elapsed().as_secs_f64();
                        let eta = if p.done == p.total {
                            if p.unit == "tiles" { "Tile pass complete; finalization may follow".into() }
                            else { "Stage complete; finalization may follow".into() }
                        } else if p.done == 0 || p.seconds_per_unit <= 0.0 {
                            if let Some(estimate) = t.decode_estimate {
                                historical_decode_eta(estimate, t.stage_start.elapsed())
                            } else { "Estimating remaining time".into() }
                        } else if remaining <= 0.0 {
                            "Recalculating after next update".into()
                        } else {
                            format!("~{} remaining in this stage", duration_text(remaining))
                        };
                        ui.label(RichText::new(eta).color(SUB));
                    } else if let Some(estimate) = t.decode_estimate {
                        ui.label(RichText::new(historical_decode_eta(estimate, t.stage_start.elapsed())).color(SUB));
                    } else {
                        ui.label(RichText::new("ETA unavailable until measurable progress is reported").color(SUB));
                    }
                    ui.label(format!("Stage elapsed: {}", duration_text(t.stage_start.elapsed().as_secs_f64())));
                    ui.label(format!("Total elapsed: {}", duration_text(t.start.elapsed().as_secs_f64())));
                    ui.label(RichText::new("Estimates cover the current stage, not subsequent stages.").size(12.).color(SUB));
                    ui.separator();
                    if ui.add_enabled(!cancelled, Button::new("Cancel job")).clicked() {
                        t.cancel.store(true, Ordering::Relaxed);
                    }
                });
        }
        if let Some(what) = self.question {
            Window::new("Unsaved changes")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("Save this film before leaving it?");
                    ui.horizontal(|ui| {
                        if ui.button("Keep editing").clicked() {
                            self.question = None;
                        }
                        if ui.button("Discard").clicked() {
                            self.question = None;
                            self.switch_to(what);
                        }
                        if ui.button("Save").clicked() {
                            self.save(false);
                            if !self.dirty {
                                self.question = None;
                                self.switch(what);
                            }
                        }
                    });
                });
        }
        if self.p != before {
            self.halt();
            self.pos = self.pos.min(self.p.total() - 1);
            if self.p.locate(self.pos).0 != self.idx {
                self.select(self.idx);
            }
            if self.project_epoch == epoch
                && self.path == old_path
                && self.undo.len() == history_len
                && self.redo.len() == old_redo
            {
                if self.pending.is_none() {
                    self.pending = Some(before);
                }
                self.last_edit = Instant::now();
                self.dirty = true;
            }
        }
        if self.pending.is_some() {
            if self.last_edit.elapsed() > Duration::from_millis(650) {
                self.commit_edit();
            } else {
                ctx.request_repaint_after(Duration::from_millis(700));
            }
        }
        if let Some(path) = &self.smoke {
            if self.ticks == 4 {
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            }
            for event in ctx.input(|i| i.events.clone()) {
                if let Event::Screenshot { image, .. } = event {
                    let raw: Vec<_> = image.pixels.iter().flat_map(|v| v.to_array()).collect();
                    let _ = image::save_buffer(
                        path,
                        &raw,
                        image.width() as u32,
                        image.height() as u32,
                        image::ColorType::Rgba8,
                    );
                    self.closing = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.halt();
        if let Some(t) = &self.task {
            t.cancel.store(true, Ordering::Relaxed);
        }
        if self.dirty {
            self.recover();
        }
    }
}
pub fn launch(e: Engine) -> Result<()> {
    let studio = Studio::new(e)?;
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1400., 860.])
            .with_min_inner_size([1020., 670.]),
        ..Default::default()
    };
    eframe::run_native(
        "Kinethera | Local filmmaking studio",
        options,
        Box::new(move |cc| {
            install_font_fallback(&cc.egui_ctx);
            skin(&cc.egui_ctx);
            Ok(Box::new(studio))
        }),
    )
    .map_err(|e| anyhow::anyhow!(e.to_string()))
    .context("Open Kinethera")
}
