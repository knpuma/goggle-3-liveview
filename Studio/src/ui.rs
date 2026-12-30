mod monitor;
use crate::{
    engine::{self, Feed, Res, Work, err},
    input, media,
    prefs::Prefs,
    replay,
    timing::{Clock, History, Sync as Timeline, Timer},
    update,
};
use eframe::egui::{Frame as Panel, *};
use std::{
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
const LIME: Color32 = Color32::from_rgb(217, 250, 71);
const BLACK: Color32 = Color32::from_rgb(11, 13, 16);
const CARD: Color32 = Color32::from_rgb(31, 35, 41);
const DIM: Color32 = Color32::from_rgb(170, 178, 192);
const RED: Color32 = Color32::from_rgb(254, 93, 97);
const COLORS: [Color32; 8] = [
    Color32::from_rgb(94, 240, 207),
    Color32::from_rgb(113, 181, 255),
    Color32::from_rgb(255, 186, 99),
    Color32::from_rgb(237, 156, 235),
    Color32::from_rgb(250, 128, 114),
    Color32::WHITE,
    Color32::from_rgb(152, 251, 152),
    Color32::GOLD,
];
fn t(es: bool, a: &'static str, b: &'static str) -> &'static str {
    if es { a } else { b }
}
fn action(ui: &mut Ui, title: &str, color: Color32) -> bool {
    ui.add(
        Button::new(RichText::new(title).strong().color(BLACK))
            .fill(color)
            .min_size(vec2(78., 31.)),
    )
    .clicked()
}
fn fit(rect: Rect) -> Rect {
    let w = rect.width().min(rect.height() * 16. / 9.).max(1.);
    Rect::from_center_size(rect.center(), vec2(w, w * 9. / 16.))
}
fn draw(ui: &Ui, tex: &TextureHandle, rect: Rect, uv: Rect, tint: Color32) {
    ui.painter().image(tex.id(), rect, uv, tint);
}
const FULL: Rect = Rect {
    min: pos2(0., 0.),
    max: pos2(1., 1.),
};
fn artwork(ctx: &Context, bytes: &[u8], name: &str, max: u32) -> TextureHandle {
    let pic = image::load_from_memory(bytes)
        .unwrap()
        .thumbnail(max, max)
        .to_rgba8();
    let size = [pic.width() as usize, pic.height() as usize];
    ctx.load_texture(
        name,
        ColorImage::from_rgba_unmultiplied(size, &pic),
        TextureOptions::LINEAR,
    )
}
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Home,
    Live,
    Multi,
    Sim,
}
#[derive(Clone, Copy, PartialEq)]
enum Pane {
    None,
    Settings,
    Performance,
    Obs,
    Pilots,
    Timing,
    Wifi,
}
// Update the same texture storage while the feed dimensions stay fixed. A
// second viewport may still own the previous upload until paint completes.
fn preview(
    staging: &mut Option<Arc<ColorImage>>,
    data: &[u8],
    size: [usize; 2],
    step: usize,
) -> Arc<ColorImage> {
    let empty = || {
        Arc::new(ColorImage {
            size,
            pixels: Vec::new(),
        })
    };
    let img = staging.get_or_insert_with(empty);
    if Arc::get_mut(img).is_none() {
        *img = empty();
    }
    let pixels = Arc::get_mut(img).unwrap();
    pixels.size = size;
    pixels.pixels.clear();
    pixels.pixels.reserve(size[0] * size[1]);
    if data.len() == media::nv12::SIZE {
        let (y, uv) = data.split_at(1920 * 1080);
        let rgb = |luma, c: &[u8]| {
            let [r, g, b] = media::nv12::rgb(luma, c[0], c[1]);
            Color32::from_rgb(r, g, b)
        };
        for (pair, chroma) in y.chunks_exact(3840).zip(uv.chunks_exact(1920)) {
            for line in pair.chunks_exact(1920).take(2 / step) {
                let groups = line.chunks_exact(2).zip(chroma.chunks_exact(2));
                if step == 2 {
                    pixels.pixels.extend(groups.map(|(l, c)| rgb(l[0], c)));
                } else {
                    pixels
                        .pixels
                        .extend(groups.flat_map(|(l, c)| [rgb(l[0], c), rgb(l[1], c)]));
                }
            }
        }
        return img.clone();
    }
    for row in data.chunks_exact(7680).step_by(step) {
        pixels.pixels.extend(
            row.chunks_exact(step * 4)
                .map(|p| Color32::from_rgb(p[2], p[1], p[0])),
        );
    }
    img.clone()
}
#[derive(Default)]
struct Channel {
    source: Arc<Feed>,
    input: Option<Work>,
    texture: Option<TextureHandle>,
    staging: Option<Arc<ColorImage>>,
    shown: u64,
    skip: u64,
    auto: bool,
    fps: u64,
    previous: u64,
    lost: Option<Instant>,
}
impl Channel {
    fn refresh(&mut self, ctx: &Context, i: usize, second: Option<f64>, full: bool, low: bool) {
        let n = self.source.count.load(Relaxed);
        if let Some(dt) = second {
            self.fps = (n.saturating_sub(self.previous) as f64 / dt).round() as u64;
            self.previous = n
        }
        let Some((f, more)) = self.source.preview(low) else {
            self.texture = None;
            self.staging = None;
            if self.input.is_some() {
                self.lost.get_or_insert(Instant::now());
            } else {
                self.lost = None
            }
            return;
        };
        self.lost = None;
        if more {
            ctx.request_repaint_after(Duration::from_millis(1));
        }
        let size = if full { [1920, 1080] } else { [960, 540] };
        if self.shown == f.number && self.texture.as_ref().is_some_and(|t| t.size() == size) {
            return;
        }
        self.skip += f.number.saturating_sub(self.shown + 1);
        self.shown = f.number;
        let step = if full { 1 } else { 2 };
        let img = preview(&mut self.staging, &f.pixels, size, step);
        match &mut self.texture {
            Some(tex) if tex.size() == size => tex.set_partial([0, 0], img, TextureOptions::LINEAR),
            Some(tex) => tex.set(img, TextureOptions::LINEAR),
            None => {
                self.texture =
                    Some(ctx.load_texture(format!("Feed-{i}"), img, TextureOptions::LINEAR))
            }
        }
    }
}
type Choices = Vec<(String, String)>;
type Scan = JoinHandle<(Choices, Choices)>;
struct Wifi {
    host: String,
    port: u16,
    path: String,
    adapter: String,
    count: usize,
}
pub struct Studio {
    #[cfg(feature = "ui-check")]
    stage: usize,
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    sim: crate::sim::Sim,
    prefs: Prefs,
    mode: Mode,
    pane: Pane,
    selected: Option<usize>,
    channel: usize,
    slots: [Channel; 4],
    monitor: crate::health::Monitor,
    check: monitor::Preflight,
    recordings: [Option<Work>; 5],
    skips: [Arc<AtomicU64>; 5],
    clock: [Clock; 4],
    timer: Timer,
    poll: Option<JoinHandle<Res<History>>>,
    sync: Option<Timeline>,
    next: Instant,
    heat: u32,
    round: u32,
    parked: Option<(usize, String)>,
    obs: bool,
    live_output: Option<usize>,
    program: usize,
    board: bool,
    devices: Choices,
    adapters: Choices,
    scan: Option<Scan>,
    wifi: Wifi,
    note: String,
    jobs: Vec<JoinHandle<Res<String>>>,
    updates: Option<JoinHandle<Res<Option<String>>>>,
    tag: Option<String>,
    last: Instant,
    icons: Vec<TextureHandle>,
    art: TextureHandle,
}
impl Studio {
    pub fn new(ctx: &Context) -> Self {
        ctx.style_mut(|style| {
            let mut v = Visuals::dark();
            v.panel_fill = Color32::from_rgb(16, 18, 21);
            v.window_fill = CARD;
            v.selection.bg_fill = Color32::from_rgb(70, 87, 27);
            v.selection.stroke = Stroke::new(1.0f32, LIME);
            v.widgets.inactive.bg_fill = Color32::from_rgb(45, 50, 59);
            v.widgets.inactive.weak_bg_fill = Color32::from_rgb(45, 50, 59);
            v.widgets.inactive.fg_stroke.color = Color32::from_gray(230);
            v.hyperlink_color = COLORS[0];
            style.visuals = v;
            style.spacing.item_spacing = vec2(8., 8.);
            style.spacing.button_padding = vec2(12., 7.);
            style
                .text_styles
                .insert(TextStyle::Button, FontId::proportional(14.));
            style
                .text_styles
                .insert(TextStyle::Body, FontId::proportional(14.));
        });
        let icons = [
            include_bytes!("../../assets/FPVStudio.png").as_slice(),
            include_bytes!("../../assets/AppIcon.png"),
            include_bytes!("../../assets/Multi.png"),
            include_bytes!("../../assets/SimIcon.png"),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, b)| artwork(ctx, b, &format!("icon{i}"), 112))
        .collect();
        Self {
            #[cfg(feature = "ui-check")]
            stage: 0,
            prefs: Prefs::load(),
            mode: Mode::Home,
            pane: Pane::None,
            selected: None,
            channel: 0,
            slots: std::array::from_fn(|_| {
                let s = Channel::default();
                let ui = ctx.clone();
                s.source.on_video(move || {
                    ui.request_repaint_after_for(Duration::from_millis(1), ViewportId::ROOT)
                });
                s
            }),
            monitor: Default::default(),
            check: Default::default(),
            recordings: Default::default(),
            skips: Default::default(),
            clock: Default::default(),
            timer: Timer::default(),
            poll: None,
            sync: None,
            next: Instant::now(),
            heat: 1,
            round: 1,
            parked: None,
            obs: false,
            live_output: None,
            program: 0,
            board: false,
            devices: vec![],
            adapters: vec![],
            scan: None,
            wifi: Wifi {
                host: "192.168.42.1".into(),
                port: 554,
                path: "/".into(),
                adapter: String::new(),
                count: 1,
            },
            note: String::new(),
            jobs: vec![],
            updates: None,
            tag: None,
            last: Instant::now(),
            icons,
            art: artwork(ctx, include_bytes!("../../assets/Modes.png"), "Modes", 1600),
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            sim: Default::default(),
        }
    }
    fn busy(&self) -> bool {
        self.slots.iter().any(|s| s.input.is_some()) || self.recordings.iter().any(Option::is_some)
    }
    fn search(&mut self) {
        if self.scan.is_none() {
            self.scan = Some(thread::spawn(|| {
                let mut d = input::devices();
                d.extend(media::cameras());
                (d, input::adapters())
            }))
        }
    }
    fn go(&mut self, m: Mode) {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        if self.mode == Mode::Sim {
            self.sim.stop()
        }
        if m == Mode::Sim && (self.busy() || self.obs || self.board) {
            self.note = t(
                self.prefs.es,
                "Desconecta las entradas, cierra las salidas y termina de guardar.",
                "Disconnect inputs, close outputs and finish saving.",
            )
            .into();
            return;
        }
        if m == Mode::Live {
            let free = (0..4)
                .find(|&i| self.prefs.grid.ids[i].starts_with("dji:"))
                .or_else(|| (0..4).find(|&i| self.slots[i].input.is_none()));
            let Some(i) = free else {
                self.note = t(
                    self.prefs.es,
                    "Libera un canal en Multi.",
                    "Free one channel in Multi.",
                )
                .into();
                return;
            };
            self.channel = i;
            if !self.prefs.grid.ids[i].starts_with("dji:") {
                self.parked = Some((i, std::mem::take(&mut self.prefs.grid.ids[i])))
            }
        }
        if m == Mode::Home {
            if let Some((i, id)) = self.parked.take() {
                if self.slots[i].input.is_none() {
                    self.prefs.grid.ids[i] = id
                }
            }
            self.live_output = (self.mode == Mode::Live).then_some(self.channel)
        } else {
            self.selected = None
        }
        self.mode = m;
        self.pane = Pane::None;
        self.note.clear();
        if matches!(m, Mode::Live | Mode::Multi) {
            self.search()
        }
    }
    fn toggle(&mut self, i: usize) {
        let es = self.prefs.es;
        let s = &mut self.slots[i];
        if let Some(job) = &s.input {
            job.stop();
            s.auto = false;
            return;
        }
        let id = self.prefs.grid.ids[i].clone();
        if id.is_empty()
            || self
                .prefs
                .grid
                .ids
                .iter()
                .enumerate()
                .any(|(j, x)| j != i && *x == id)
        {
            self.note = t(
                es,
                "Elige una entrada distinta por piloto.",
                "Choose a separate input for each pilot.",
            )
            .into();
            return;
        }
        self.check.reset(i);
        s.shown = 0;
        s.skip = 0;
        s.previous = 0;
        s.fps = 0;
        s.lost = None;
        s.auto = self.prefs.profile.auto;
        s.input = Some(engine::connect(id, s.source.clone(), self.prefs.profile));
        self.note.clear();
    }
    fn rec(&mut self, i: usize) {
        if let Some(w) = &self.recordings[i] {
            w.stop();
            return;
        }
        let feeds: Vec<_> = if i == 4 {
            self.slots.iter().map(|s| s.source.clone()).collect()
        } else {
            vec![self.slots[i].source.clone()]
        };
        if !feeds.iter().any(|f| f.frame().is_some()) {
            self.note = t(self.prefs.es, "Esperando vídeo", "Waiting for video").into();
            return;
        }
        let label = if i == 4 {
            "Mosaic".into()
        } else {
            format!("Pilot-{}", i + 1)
        };
        self.skips[i].store(0, Relaxed);
        self.recordings[i] = Some(engine::record(
            feeds,
            self.prefs.profile,
            label,
            self.skips[i].clone(),
        ))
    }
    fn tick(&mut self, ctx: &Context) {
        let es = self.prefs.es;
        if self.scan.as_ref().is_some_and(|s| s.is_finished()) {
            if let Ok((devices, adapters)) = self.scan.take().unwrap().join() {
                self.devices = devices;
                self.adapters = adapters;
                if self.mode == Mode::Live
                    && !self
                        .devices
                        .iter()
                        .any(|(id, _)| id == &self.prefs.grid.ids[self.channel])
                    && self.slots[self.channel].input.is_none()
                {
                    self.prefs.grid.ids[self.channel].clear()
                }
                if self.mode == Mode::Live && self.prefs.grid.ids[self.channel].is_empty() {
                    if let Some((id, _)) =
                        self.devices.iter().find(|(id, _)| id.starts_with("dji:"))
                    {
                        self.prefs.grid.ids[self.channel] = id.clone()
                    }
                }
            }
        }
        if self.updates.as_ref().is_some_and(|h| h.is_finished()) {
            match self.updates.take().unwrap().join() {
                Ok(Ok(Some(tag))) => {
                    self.tag = Some(tag);
                    self.note.clear()
                }
                Ok(Ok(None)) => {
                    self.note = t(es, "Tienes la última versión.", "Up to date.").into()
                }
                Ok(Err(e)) => self.note = e,
                _ => self.note = "GitHub".into(),
            }
        }
        let mut n = 0;
        while n < self.jobs.len() {
            if self.jobs[n].is_finished() {
                self.note = self
                    .jobs
                    .swap_remove(n)
                    .join()
                    .unwrap_or_else(|_| Err("Task".into()))
                    .unwrap_or_else(|e| e)
            } else {
                n += 1
            }
        }
        let second = (self.last.elapsed().as_secs() >= 1).then(|| {
            let dt = self.last.elapsed().as_secs_f64();
            self.last = Instant::now();
            dt
        });
        for i in 0..4 {
            let full = (self.mode == Mode::Live && i == self.channel)
                || self.selected == Some(i)
                || (self.obs && self.output() == Some(i));
            let s = &mut self.slots[i];
            if s.input.as_ref().is_some_and(Work::finished) {
                if let Err(e) = s.input.take().unwrap().join() {
                    self.note = format!("{} · {e}", self.prefs.grid.names[i])
                }
                if let Some(r) = &self.recordings[i] {
                    r.stop()
                }
                s.source.clear();
                s.auto = false;
            }
            if self.mode == Mode::Multi
                || (self.mode == Mode::Live && i == self.channel)
                || self.obs
            {
                s.refresh(ctx, i, second, full, self.prefs.profile.low)
            } else {
                s.texture = None;
                s.staging = None;
            }
            if s.auto && s.source.frame().is_some() {
                s.auto = false;
                if self.recordings[i].is_none() {
                    self.rec(i)
                }
            }
        }
        if self.slots.iter().all(|s| s.input.is_none()) {
            if let Some(r) = &self.recordings[4] {
                r.stop()
            }
        }
        self.monitor
            .poll(matches!(self.mode, Mode::Live | Mode::Multi));
        if second.is_some() {
            self.refresh_check();
        }
        for r in &mut self.recordings {
            if r.as_ref().is_some_and(Work::finished) {
                self.note = match r.take().unwrap().join() {
                    Ok(_) => t(es, "MP4 guardado", "MP4 saved").into(),
                    Err(e) => e,
                }
            }
        }
        if self.poll.as_ref().is_some_and(|h| h.is_finished()) {
            let result = self
                .poll
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("Timer".into()))
                .and_then(|history| {
                    if let Some(sync) = &mut self.sync {
                        sync.apply(history, &mut self.clock, Instant::now())?
                    } else {
                        self.note = history.intervals()
                    }
                    Ok(())
                });
            if let Err(e) = result {
                self.note = e;
                self.sync = None
            }
        }
        if self.sync.is_some() && self.poll.is_none() && Instant::now() >= self.next {
            self.next = Instant::now() + Duration::from_secs(1);
            let timer = self.timer.clone();
            self.poll = Some(thread::spawn(move || timer.poll()))
        }
        ctx.request_repaint_after(Duration::from_millis(if self.busy() || self.obs {
            // Frames wake the UI. Keep a watchdog for stalled inputs.
            80
        } else if self.board || self.mode == Mode::Sim {
            40
        } else {
            200
        }));
    }
    fn top(&mut self, ui: &mut Ui) {
        let es = self.prefs.es;
        ui.horizontal_centered(|ui| {
            ui.add(Image::new(&self.icons[0]).fit_to_exact_size(vec2(38., 38.)));
            ui.label(
                RichText::new("FPV STUDIO")
                    .strong()
                    .italics()
                    .size(22.)
                    .color(Color32::WHITE),
            );
            ui.label(
                RichText::new(env!("CARGO_PKG_VERSION"))
                    .color(LIME)
                    .monospace(),
            );
            if self.mode != Mode::Home {
                ui.separator();
                if ui.button(t(es, "Inicio", "Home")).clicked() {
                    self.go(Mode::Home)
                }
                ui.label(
                    RichText::new(match self.mode {
                        Mode::Live => "LiveView",
                        Mode::Multi => "Multi",
                        Mode::Sim => "SimView",
                        _ => "",
                    })
                    .strong()
                    .color(LIME)
                    .size(18.),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(if es { "EN" } else { "ES" }).clicked() {
                    self.prefs.es = !es
                }
                if self.mode == Mode::Home {
                    if let Some(tag) = self.tag.clone() {
                        if action(
                            ui,
                            &format!("{} {tag}", t(es, "Descargar", "Download")),
                            LIME,
                        ) {
                            self.note = t(es, "Descargando…", "Downloading…").into();
                            self.tag = None;
                            self.jobs.push(thread::spawn(move || {
                                update::download(&tag).map(|p| p.display().to_string())
                            }))
                        }
                    } else if ui
                        .add_enabled(
                            self.updates.is_none(),
                            Button::new(t(es, "Actualizar", "Update")),
                        )
                        .clicked()
                    {
                        self.note =
                            t(es, "Buscando actualizaciones…", "Checking for updates…").into();
                        self.updates = Some(thread::spawn(update::check))
                    }
                }
                if matches!(self.mode, Mode::Live | Mode::Multi) {
                    for (pane, label) in [
                        (Pane::Settings, t(es, "Vídeo", "Video")),
                        (Pane::Obs, "OBS"),
                        (Pane::Timing, t(es, "Tiempos", "Timing")),
                        (Pane::Pilots, t(es, "Pilotos", "Pilots")),
                    ] {
                        if self.mode == Mode::Live && matches!(pane, Pane::Timing | Pane::Pilots) {
                            continue;
                        }
                        if ui.selectable_label(self.pane == pane, label).clicked() {
                            self.pane = if self.pane == pane { Pane::None } else { pane }
                        }
                    }
                }
                let n = self.recordings.iter().flatten().count();
                if n > 0 {
                    ui.colored_label(RED, format!("REC × {n}"));
                }
            });
        });
    }
    fn home(&mut self, ui: &mut Ui) {
        let es = self.prefs.es;
        let w = (ui.available_width() - 56.).clamp(650., 1100.);
        let h = ((ui.available_height() - 138.) / 3.).clamp(115., 166.);
        let x = ui.max_rect().center().x - w / 2.;
        let y = ui.max_rect().center().y - (3. * h + 94.) / 2.;
        let p = ui.painter();
        p.text(
            pos2(x, y),
            Align2::LEFT_TOP,
            t(es, "Aplicaciones", "Applications"),
            FontId::proportional(27.),
            Color32::WHITE,
        );
        for (i, (mode, name, desc)) in [
            (
                Mode::Live,
                "LiveView",
                t(
                    es,
                    "Vídeo en directo y grabación desde unas DJI Goggles 3 por USB.",
                    "View and record one pair of DJI Goggles 3 over USB.",
                ),
            ),
            (
                Mode::Multi,
                "Multi",
                t(
                    es,
                    "Combina hasta cuatro pilotos, registra vueltas y emite con OBS.",
                    "Combine up to four pilots, time laps and broadcast with OBS.",
                ),
            ),
            (
                Mode::Sim,
                "SimView",
                t(
                    es,
                    "Envía la imagen del simulador del Mac a tus gafas DJI.",
                    "Stream your Mac simulator to your DJI goggles.",
                ),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let enabled = i != 2 || cfg!(all(target_os = "macos", target_arch = "aarch64"));
            let r = Rect::from_min_size(pos2(x, y + 47. + (h + 13.) * i as f32), vec2(w, h));
            let hit = ui.interact(
                r,
                ui.id().with(i),
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let tint = if enabled {
                Color32::WHITE
            } else {
                Color32::from_gray(97)
            };
            let hot = enabled && hit.hovered();
            p.rect_filled(
                r,
                10.,
                if hot {
                    Color32::from_rgb(44, 49, 56)
                } else {
                    CARD
                },
            );
            let art = Rect::from_min_size(r.min, vec2(h * 1.65, h));
            let a = pos2((i % 2) as f32 * 0.5 + 0.006, (i / 2) as f32 * 0.5 + 0.006);
            draw(
                ui,
                &self.art,
                art,
                Rect::from_min_size(a, vec2(0.488, 0.488)),
                tint,
            );
            let left = art.right() + 20.;
            draw(
                ui,
                &self.icons[i + 1],
                Rect::from_min_size(pos2(left, r.center().y - 39.), vec2(38., 38.)),
                FULL,
                tint,
            );
            p.text(
                pos2(left + 49., r.center().y - 20.),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(25.),
                tint,
            );
            let text = p.layout(
                desc.into(),
                FontId::proportional(15.),
                if enabled { DIM } else { tint },
                w - art.width() - 224.,
            );
            p.galley(pos2(left, r.center().y + 7.), text, DIM);
            let btn = Rect::from_center_size(pos2(r.right() - 100., r.center().y), vec2(162., 40.));
            p.rect_filled(btn, 6., if enabled { LIME } else { BLACK });
            p.text(
                btn.center(),
                Align2::CENTER_CENTER,
                if enabled {
                    t(es, "Abrir", "Open")
                } else {
                    t(es, "Solo Mac · Apple Silicon", "Apple Silicon Mac only")
                },
                FontId::proportional(14.),
                if enabled { BLACK } else { tint },
            );
            if hit
                .on_hover_cursor(if enabled {
                    CursorIcon::PointingHand
                } else {
                    CursorIcon::Default
                })
                .clicked()
            {
                self.go(mode)
            }
        }
    }
    fn output(&self) -> Option<usize> {
        if self.mode == Mode::Live {
            return Some(self.channel);
        }
        if self.mode == Mode::Home && self.live_output.is_some() {
            return self.live_output;
        }
        match self.program {
            1 => self.selected,
            2..=5 => Some(self.program - 2),
            _ => None,
        }
    }
    fn tile(&self, ui: &Ui, r: Rect, i: usize, program: bool) {
        let s = &self.slots[i];
        let p = ui.painter();
        let es = self.prefs.es;
        let grid = &self.prefs.grid;
        p.rect_filled(
            r,
            if program { 0. } else { 5. },
            if program { Color32::BLACK } else { CARD },
        );
        if let Some(tex) = &s.texture {
            draw(ui, tex, fit(r), FULL, Color32::WHITE)
        } else if !program {
            let label = if let Some(time) = s.lost {
                format!(
                    "{} · {} s",
                    t(es, "Sin señal", "No signal"),
                    time.elapsed().as_secs()
                )
            } else if self.mode == Mode::Live {
                t(
                    es,
                    "Conecta las gafas por USB y activa OTG y la vista compartida.",
                    "Connect your goggles via USB and enable OTG and LiveView sharing.",
                )
                .into()
            } else {
                format!("{}  {:02}", t(es, "Entrada", "Input"), i + 1)
            };
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(if r.width() < 320. { 13. } else { 17. }),
                DIM,
            );
        }
        let info = if program { self.prefs.overlays } else { 2 };
        if info == 0 || program && self.mode != Mode::Live && !grid.visible[i] {
            return;
        }
        let mut label = if self.mode == Mode::Live {
            "LiveView".into()
        } else {
            grid.names[i].clone()
        };
        if info == 2 && r.width() > 330. {
            label.push_str(&format!("   {} fps", s.fps));
            if self.mode != Mode::Live && self.clock[i].running() != "—" {
                label.push_str(&format!(
                    "   L{}   {}",
                    self.clock[i].laps.len(),
                    self.clock[i].last()
                ))
            }
        }
        let p = p.with_clip_rect(r.intersect(ui.clip_rect()));
        let color = COLORS[grid.colors[i] % 8];
        let text = p.layout_no_wrap(label, FontId::proportional(15.), Color32::WHITE);
        let b = Rect::from_min_size(r.min + vec2(9., 9.), text.size() + vec2(23., 12.));
        p.rect_filled(b, 4., Color32::from_black_alpha(202));
        p.rect_filled(Rect::from_min_size(b.min, vec2(4., b.height())), 2., color);
        p.galley(b.min + vec2(13., 6.), text, Color32::WHITE);
        if !program && self.recordings[i].is_some() {
            p.circle_filled(r.right_top() + vec2(-18., 21.), 6., RED);
        }
    }
    fn canvas(&mut self, ui: &mut Ui, area: Rect, program: bool) {
        let focus = if program {
            self.output()
        } else if self.mode == Mode::Live {
            Some(self.channel)
        } else {
            self.selected
        };
        let r = if program { fit(area) } else { area };
        if let Some(i) = focus {
            if program || self.mode == Mode::Live {
                self.tile(ui, r, i, program);
                return;
            }
        }
        let mut next = focus;
        let mut pos = 0;
        for i in 0..4 {
            let cell = if let Some(selected) = focus {
                let split = r.right() - r.width() * 0.247;
                if selected == i {
                    Rect::from_min_max(r.min, pos2(split, r.bottom()))
                } else {
                    let origin = pos2(split, r.top() + r.height() / 3. * pos as f32);
                    pos += 1;
                    Rect::from_min_size(origin, vec2(r.right() - split, r.height() / 3.))
                }
            } else {
                let s = r.size() / 2.;
                Rect::from_min_size(r.min + vec2(s.x * (i % 2) as f32, s.y * (i / 2) as f32), s)
            };
            let cell = cell.shrink(if program { 0. } else { 3. });
            self.tile(ui, cell, i, program);
            if !program {
                let hit = ui
                    .interact(cell, ui.id().with(("focus", i)), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                if hit.hovered() {
                    ui.painter().rect_stroke(
                        cell,
                        5.,
                        Stroke::new(1.5f32, LIME),
                        StrokeKind::Inside,
                    );
                }
                if hit.clicked() {
                    next = if focus == Some(i) { None } else { Some(i) }
                }
            }
        }
        if !program {
            self.selected = next
        }
    }
    fn controls(&mut self, ui: &mut Ui, i: usize) {
        let es = self.prefs.es;
        let multi = self.mode == Mode::Multi;
        let running = self.slots[i].input.is_some();
        let recording = self.recordings[i].is_some();
        ui.push_id(i, |ui| {
            ui.horizontal(|ui| {
                if multi {
                    ui.colored_label(
                        COLORS[self.prefs.grid.colors[i] % 8],
                        format!("{:02}", i + 1),
                    );
                    ui.add(
                        TextEdit::singleline(&mut self.prefs.grid.names[i])
                            .desired_width(100.)
                            .char_limit(26),
                    );
                }
                // Leave room for the recording controls even when a device
                // supplies a long name or the performance panel is open.
                let visible = ui.clip_rect().right() - ui.cursor().left();
                let w = (visible - if multi { 416. } else { 360. }).clamp(115., 400.);
                let id = self.prefs.grid.ids[i].clone();
                let label = self
                    .devices
                    .iter()
                    .find(|(k, _)| *k == id)
                    .map(|d| d.1.clone())
                    .unwrap_or_else(|| {
                        if id.is_empty() {
                            t(es, "Sin asignar", "Unassigned").into()
                        } else {
                            id.clone()
                        }
                    });
                ui.add_enabled_ui(!running, |ui| {
                    ui.set_max_width(w);
                    ComboBox::from_id_salt("input")
                        .width(w)
                        .truncate()
                        .selected_text(label)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.prefs.grid.ids[i],
                                String::new(),
                                t(es, "Sin asignar", "Unassigned"),
                            );
                            for (key, label) in &self.devices {
                                if !multi && !key.starts_with("dji:") {
                                    continue;
                                }
                                let taken = self
                                    .prefs
                                    .grid
                                    .ids
                                    .iter()
                                    .enumerate()
                                    .any(|(j, k)| j != i && k == key);
                                ui.add_enabled_ui(!taken, |ui| {
                                    ui.selectable_value(
                                        &mut self.prefs.grid.ids[i],
                                        key.clone(),
                                        label,
                                    );
                                });
                            }
                            if multi && ui.button("Walksnail · RTSP").clicked() {
                                self.channel = i;
                                self.wifi.count = 1;
                                self.pane = Pane::Wifi;
                                ui.close_menu()
                            }
                        });
                });
                if ui
                    .add_enabled(
                        running || !id.is_empty(),
                        Button::new(if running {
                            t(es, "Desconectar", "Disconnect")
                        } else {
                            t(es, "Conectar", "Connect")
                        }),
                    )
                    .on_hover_text(if cfg!(windows) {
                        t(
                            es,
                            "Windows puede pedir autorización para configurar el adaptador USB.",
                            "Windows may request approval to configure the USB adapter.",
                        )
                    } else {
                        t(
                            es,
                            "Activa OTG y la vista compartida en las DJI.",
                            "Enable OTG and sharing on DJI goggles.",
                        )
                    })
                    .clicked()
                {
                    self.toggle(i)
                }
                if ui
                    .add_enabled(
                        running || recording,
                        Button::new(
                            RichText::new(if recording { "STOP" } else { "REC" }).color(RED),
                        ),
                    )
                    .clicked()
                {
                    self.rec(i)
                }
                if recording && let Some(saving) = self.slots[i].source.direct_status() {
                    ui.colored_label(
                        if saving { LIME } else { COLORS[2] },
                        if saving {
                            "H.264"
                        } else {
                            t(es, "Espera", "Waiting")
                        },
                    )
                    .on_hover_text(if saving {
                        t(
                            es,
                            "Guardando la señal original",
                            "Saving the original feed",
                        )
                    } else {
                        t(es, "Esperando fotograma clave", "Waiting for a keyframe")
                    });
                }
                if ui.add_enabled(running, Button::new("PNG")).clicked() {
                    if let Some(f) = self.slots[i].source.frame() {
                        self.jobs.push(thread::spawn(move || {
                            engine::snapshot(f, i + 1).map(|_| "PNG".into())
                        }))
                    }
                }
                if multi
                    && ui
                        .add_enabled(self.sync.is_none(), Button::new(t(es, "Vuelta", "Lap")))
                        .clicked()
                {
                    self.clock[i].mark(Instant::now())
                }
                if self.prefs.profile.replay
                    && running
                    && id.starts_with("dji:")
                    && ui.button("Replay 30 s").clicked()
                {
                    if let Some(data) = self.slots[i].source.replay.lock().unwrap().snapshot() {
                        self.jobs.push(thread::spawn(move || {
                            replay::save(data, i + 1).map(|_| "MP4".into())
                        }))
                    } else {
                        self.note =
                            t(es, "Esperando fotograma clave", "Waiting for a keyframe").into()
                    }
                }
            })
        });
    }
    fn options(&mut self, ui: &mut Ui) {
        let es = self.prefs.es;
        ui.horizontal(|ui| {
            ui.heading(match self.pane {
                Pane::Performance => t(es, "Rendimiento", "Performance"),
                Pane::Settings => t(es, "Vídeo y grabación", "Video and recording"),
                Pane::Obs => "OBS",
                Pane::Wifi => "Walksnail · RTSP",
                Pane::Pilots => t(es, "Pilotos", "Pilots"),
                _ => t(es, "Cronometraje", "Timing"),
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("×").clicked() {
                    self.pane = Pane::None
                }
            });
        });
        ui.separator();
        match self.pane {
            Pane::Performance => self.performance(ui),
            Pane::Settings => {
                let p = &mut self.prefs.profile;
                ui.label(t(es, "Siguiente grabación · MP4", "Next recording · MP4"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut p.hevc, false, "H.264");
                    ui.selectable_value(&mut p.hevc, true, "H.265");
                });
                ui.horizontal(|ui| {
                    for (i, label) in [
                        t(es, "Ahorro", "Compact"),
                        t(es, "Equilibrada", "Balanced"),
                        t(es, "Alta", "High"),
                    ]
                    .iter()
                    .enumerate()
                    {
                        ui.selectable_value(&mut p.quality, i, *label);
                    }
                });
                ui.label(format!("1080p  ·  {} Mb/s", p.bitrate() / 1_000_000));
                if !p.hevc {
                    ui.checkbox(
                        &mut p.direct,
                        t(
                            es,
                            "DJI · Guardar H.264 original",
                            "DJI · Save original H.264",
                        ),
                    );
                    if p.direct {
                        ui.small(t(es,"La pista DJI conserva la resolución y la calidad de origen. Empieza en el siguiente fotograma clave. Las demás entradas y el mosaico usan el perfil elegido.","The DJI track keeps the source resolution and quality. Recording begins at the next keyframe. Other feeds and the mosaic use your selected profile."));
                    }
                }
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut p.minutes, 0, t(es, "Sin dividir", "Single file"));
                    ui.selectable_value(&mut p.minutes, 5, "5 min");
                    ui.selectable_value(&mut p.minutes, 10, "10 min");
                });
                ui.checkbox(
                    &mut p.auto,
                    t(es, "Grabar al recibir imagen", "Record on first frame"),
                );
                ui.separator();
                ui.label(t(es, "Al volver a conectar", "On reconnect"));
                ui.checkbox(
                    &mut p.hardware,
                    t(es, "Aceleración H.264", "H.264 acceleration"),
                );
                ui.checkbox(&mut p.low, t(es, "Baja latencia", "Low latency"));
                ui.checkbox(
                    &mut p.replay,
                    t(es, "Repetición DJI · 30 s", "DJI replay · 30 s"),
                );
                ui.label(t(
                    es,
                    "Si hay cortes en H.264, desactiva la aceleración y vuelve a conectar.",
                    "If H.264 stutters, disable acceleration and reconnect.",
                ));
                let p = *p;
                ui.separator();
                if ui
                    .button(t(
                        es,
                        "Rendimiento y diagnóstico",
                        "Performance and diagnostics",
                    ))
                    .clicked()
                {
                    self.pane = Pane::Performance;
                }
                let n = self.recordings.iter().flatten().count().max(1);
                if self
                    .slots
                    .iter()
                    .any(|s| s.source.direct_status().is_some())
                    || (p.direct && !p.hevc)
                {
                    ui.small(t(
                        es,
                        "La duración disponible varía con la señal original.",
                        "Available recording time depends on the source bitrate.",
                    ));
                } else if let Some(min) =
                    crate::benchmark::remaining(&engine::directory(), n as u64 * p.bitrate() as u64)
                {
                    ui.label(format!("≈ {min} min · {n} MP4"));
                }
                if self.mode == Mode::Multi
                    && ui
                        .add_enabled(
                            !self.busy() && self.jobs.is_empty(),
                            Button::new(t(
                                es,
                                "Probar 4 señales y mosaico",
                                "Test 4 feeds and mosaic",
                            )),
                        )
                        .on_hover_text(t(
                            es,
                            "Desconecta todas las fuentes antes de probar.",
                            "Disconnect all feeds before testing.",
                        ))
                        .clicked()
                {
                    self.note = t(es, "Midiendo…", "Measuring…").into();
                    self.jobs
                        .push(thread::spawn(move || crate::benchmark::run(p, es)))
                }
            }
            Pane::Obs => {
                let multi = self.mode == Mode::Multi;
                ui.label(t(es, "Vista previa de la salida", "Output preview"));
                let (r, _) = ui.allocate_exact_size(
                    vec2(ui.available_width(), ui.available_width() * 9. / 16.),
                    Sense::hover(),
                );
                self.canvas(ui, r, true);
                if multi {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.program, 0, t(es, "Mosaico", "Grid"));
                        ui.selectable_value(
                            &mut self.program,
                            1,
                            t(es, "Seguir visor", "Follow viewer"),
                        );
                    });
                    for i in 0..4 {
                        ui.selectable_value(
                            &mut self.program,
                            2 + i,
                            format!("0{}  {}", i + 1, self.prefs.grid.names[i]),
                        );
                    }
                }
                ui.separator();
                ui.label(t(es, "Información en pantalla", "Overlays"));
                ui.selectable_value(
                    &mut self.prefs.overlays,
                    0,
                    t(es, "Solo imagen", "Clean video"),
                );
                if multi {
                    ui.selectable_value(
                        &mut self.prefs.overlays,
                        1,
                        t(es, "Solo nombres", "Names only"),
                    );
                }
                ui.selectable_value(
                    &mut self.prefs.overlays,
                    2,
                    t(es, "Con datos", "With stats"),
                );
                if multi && self.prefs.overlays != 0 {
                    for i in 0..4 {
                        ui.checkbox(&mut self.prefs.grid.visible[i], &self.prefs.grid.names[i]);
                    }
                }
                if action(
                    ui,
                    if self.obs {
                        t(es, "Cerrar salida", "Close output")
                    } else {
                        t(es, "Abrir salida", "Open output")
                    },
                    LIME,
                ) {
                    self.obs = !self.obs
                }
                ui.label(t(es,"Captura la ventana «FPV Studio · OBS» en OBS. El OSD integrado en la señal se mantiene.","Capture the FPV Studio · OBS window in OBS. Embedded camera OSD stays visible."));
            }
            Pane::Pilots => {
                let mut swap = None;
                for i in 0..4 {
                    let g = &mut self.prefs.grid;
                    ui.horizontal(|ui| {
                        if ui
                            .button(
                                RichText::new(format!("{:02}", i + 1))
                                    .color(COLORS[g.colors[i] % 8]),
                            )
                            .clicked()
                        {
                            g.colors[i] = (g.colors[i] % 8 + 1) % 8
                        }
                        ui.add(
                            TextEdit::singleline(&mut g.names[i])
                                .char_limit(26)
                                .desired_width(148.),
                        );
                        if i > 0 && ui.button(t(es, "Subir", "Up")).clicked() {
                            swap = Some(i)
                        }
                    });
                }
                let idle = !self.busy() && self.sync.is_none();
                if let Some(i) = swap.filter(|_| idle) {
                    let g = &mut self.prefs.grid;
                    g.ids.swap(i, i - 1);
                    g.colors.swap(i, i - 1);
                    g.names.swap(i, i - 1);
                    g.visible.swap(i, i - 1);
                    self.clock.swap(i, i - 1)
                }
                ui.separator();
                ui.label(t(es, "Perfil de pilotos", "Pilot preset"));
                ui.add(TextEdit::singleline(&mut self.prefs.grid.title).char_limit(32));
                if ui.button(t(es, "Guardar perfil", "Save preset")).clicked()
                    && !self.prefs.grid.title.trim().is_empty()
                {
                    let mut g = self.prefs.grid.clone();
                    g.ids = Default::default();
                    self.prefs.layouts.retain(|v| v.title != g.title);
                    self.prefs.layouts.push(g);
                    if let Err(e) = self.prefs.save() {
                        self.note = e
                    }
                }
                ui.add_enabled_ui(idle, |ui| {
                    for layout in &self.prefs.layouts {
                        if ui.button(&layout.title).clicked() {
                            let ids = self.prefs.grid.ids.clone();
                            self.prefs.grid = layout.clone();
                            self.prefs.grid.ids = ids;
                            self.clock = Default::default()
                        }
                    }
                });
                if !idle {
                    ui.label(t(
                        es,
                        "Detén las entradas y el cronómetro antes de cambiar de perfil.",
                        "Stop all inputs and timing to switch presets.",
                    ));
                }
            }
            Pane::Wifi => {
                let w = &mut self.wifi;
                ui.label(t(
                    es,
                    "IPv4 privada de las gafas o del router",
                    "Goggles or router private IPv4",
                ));
                ui.text_edit_singleline(&mut w.host);
                ui.horizontal(|ui| {
                    ui.label(t(es, "Primer puerto", "First port"));
                    ui.add(DragValue::new(&mut w.port).range(1..=65535));
                });
                ui.label(t(es, "Ruta RTSP", "RTSP path"));
                ui.text_edit_singleline(&mut w.path);
                ui.label(t(es, "Adaptador de red", "Network adapter"));
                ComboBox::from_id_salt("adapter")
                    .selected_text(
                        self.adapters
                            .iter()
                            .find(|(k, _)| *k == w.adapter)
                            .map_or("Auto", |v| &v.1),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut w.adapter, String::new(), "Auto");
                        for (id, label) in &self.adapters {
                            ui.selectable_value(&mut w.adapter, id.clone(), label);
                        }
                    });
                ui.add(
                    Slider::new(&mut w.count, 1..=4 - self.channel)
                        .text(t(es, "Pilotos", "Pilots")),
                );
                if w.count > 1 {
                    ui.label(t(
                        es,
                        "El router debe entregar una señal distinta en cada puerto consecutivo.",
                        "The router must supply a different feed on each consecutive port.",
                    ));
                }
                let mut ids = Vec::new();
                let mut ok = true;
                for n in 0..w.count {
                    let id = format!(
                        "rtsp://{}:{}/{}{}",
                        w.host,
                        w.port as usize + n,
                        w.path.trim_start_matches('/'),
                        if w.adapter.is_empty() {
                            String::new()
                        } else {
                            format!("#{}", w.adapter)
                        }
                    );
                    let i = self.channel + n;
                    ok &= input::valid_endpoint(&id)
                        && self.slots[i].input.is_none()
                        && !self
                            .prefs
                            .grid
                            .ids
                            .iter()
                            .enumerate()
                            .any(|(j, k)| *k == id && j != i);
                    ui.label(format!("{} · {id}", self.prefs.grid.names[i]));
                    ids.push(id)
                }
                if ui
                    .add_enabled(ok, Button::new(t(es, "Asignar", "Assign")))
                    .clicked()
                {
                    self.prefs.grid.ids[self.channel..self.channel + w.count]
                        .clone_from_slice(&ids);
                    self.pane = Pane::None
                }
                if !ok {
                    ui.label(t(
                        es,
                        "Revisa la dirección, los puertos y los canales ocupados.",
                        "Check address, ports and occupied slots.",
                    ));
                }
            }
            Pane::Timing => {
                if action(
                    ui,
                    if self.board {
                        t(es, "Cerrar tabla", "Close board")
                    } else {
                        t(es, "Ver tiempos en directo", "Show live timing")
                    },
                    LIME,
                ) {
                    self.board = !self.board
                }
                ui.label(t(
                    es,
                    "El primer paso inicia el reloj. Cada paso siguiente cierra una vuelta.",
                    "First crossing starts the clock. Each subsequent crossing completes a lap.",
                ));
                if ui
                    .add_enabled(
                        self.sync.is_none(),
                        Button::new(t(es, "Reiniciar tiempos", "Reset times")),
                    )
                    .clicked()
                {
                    self.clock = Default::default()
                }
                ui.separator();
                if self.sync.is_some() {
                    if ui
                        .button(t(es, "Detener lectura", "Stop polling"))
                        .clicked()
                    {
                        self.sync = None;
                        self.poll = None
                    }
                } else if self.poll.is_none() {
                    let timer = &mut self.timer;
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_value(&mut timer.track, false, "RotorHazard")
                            .clicked()
                        {
                            timer.port = 5000
                        }
                        if ui
                            .selectable_value(&mut timer.track, true, "FPVTrackside")
                            .clicked()
                        {
                            timer.port = 8080
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.add(TextEdit::singleline(&mut timer.host).desired_width(132.));
                        ui.add(DragValue::new(&mut timer.port).range(1..=65535));
                    });
                    if timer.track {
                        ui.label(t(
                            es,
                            "Usa nombres únicos e idénticos en ambos programas.",
                            "Use identical, unique names in both apps.",
                        ));
                    } else {
                        for i in 0..4 {
                            ui.horizontal(|ui| {
                                ui.add(DragValue::new(&mut timer.seats[i]).prefix("Node "));
                                ui.label(&self.prefs.grid.names[i]);
                            });
                        }
                    }
                    if ui
                        .button(t(es, "Conectar cronómetro", "Connect timer"))
                        .clicked()
                    {
                        timer.names = self.prefs.grid.names.clone();
                        for i in 0..4 {
                            if self.slots[i].input.is_none()
                                && self.slots.iter().any(|s| s.input.is_some())
                            {
                                timer.names[i].clear()
                            }
                        }
                        timer.saved = None;
                        self.sync = Some(Timeline::default());
                        self.next = Instant::now();
                        self.clock = Default::default();
                        self.board = true;
                    }
                    if !timer.track {
                        ui.separator();
                        ui.label(t(es, "Manga guardada", "Saved heat"));
                        ui.horizontal(|ui| {
                            ui.add(
                                DragValue::new(&mut self.heat)
                                    .prefix("ID ")
                                    .range(1..=99999),
                            );
                            ui.add(
                                DragValue::new(&mut self.round)
                                    .prefix("R ")
                                    .range(1..=99999),
                            );
                        });
                        if ui.button(t(es, "Consultar", "Read")).clicked() {
                            let mut req = timer.clone();
                            req.saved = Some((self.heat, self.round));
                            self.poll = Some(thread::spawn(move || req.poll()))
                        }
                    }
                }
            }
            _ => {}
        }
    }
    fn windows(&mut self, ctx: &Context) {
        let es = self.prefs.es;
        if self.obs {
            ctx.show_viewport_immediate(
                ViewportId::from_hash_of("obs"),
                ViewportBuilder::default()
                    .with_title("FPV Studio · OBS")
                    .with_inner_size([960., 540.]),
                |ctx, _| {
                    if ctx.input(|i| i.viewport().close_requested()) {
                        self.obs = false
                    }
                    CentralPanel::default()
                        .frame(Panel::NONE.fill(Color32::BLACK))
                        .show(ctx, |ui| {
                            self.canvas(ui, ui.max_rect(), true);
                            ctx.set_cursor_icon(CursorIcon::None);
                        });
                },
            );
        }
        if self.board {
            ctx.show_viewport_immediate(
                ViewportId::from_hash_of("times"),
                ViewportBuilder::default()
                    .with_title(t(es, "FPV Studio · Tiempos", "FPV Studio · Timing"))
                    .with_inner_size([785., 344.]),
                |ctx, _| {
                    if ctx.input(|i| i.viewport().close_requested()) {
                        self.board = false
                    }
                    CentralPanel::default().show(ctx, |ui| {
                        ui.heading(t(es, "Tiempos en directo", "Live timing"));
                        ui.separator();
                        Grid::new("laps")
                            .striped(true)
                            .spacing(vec2(19., 23.))
                            .show(ui, |ui| {
                                for header in if es {
                                    ["Piloto", "Vueltas", "En curso", "Última", "Mejor"]
                                } else {
                                    ["Pilot", "Laps", "Running", "Last", "Best"]
                                } {
                                    ui.strong(header);
                                }
                                ui.end_row();
                                for (i, c) in self.clock.iter().enumerate() {
                                    ui.colored_label(
                                        COLORS[self.prefs.grid.colors[i] % 8],
                                        &self.prefs.grid.names[i],
                                    );
                                    for val in
                                        [c.laps.len().to_string(), c.running(), c.last(), c.best()]
                                    {
                                        ui.label(RichText::new(val).monospace().size(18.));
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                },
            );
        }
    }
    fn report(&self) -> Res<String> {
        let file = engine::output("Session", "json")?;
        let results:Vec<_>=self.slots.iter().enumerate().map(|(i,s)|serde_json::json!({"pilot":self.prefs.grid.names[i],"laps_ms":self.clock[i].laps,"fps":s.fps,"frames":s.source.count.load(Relaxed),"interruptions":s.source.cuts.load(Relaxed),"preview_skipped":s.skip,"recording_skipped":self.skips[i].load(Relaxed)})).collect();
        std::fs::write(&file, serde_json::to_vec_pretty(&results).map_err(err)?).map_err(err)?;
        Ok(file.display().to_string())
    }
    fn bottom(&mut self, ui: &mut Ui) {
        let es = self.prefs.es;
        if matches!(self.mode, Mode::Live | Mode::Multi) {
            self.resources(ui);
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(t(es, "Grabaciones", "Recordings")).clicked() {
                let dir = engine::directory();
                let _ = std::fs::create_dir_all(&dir);
                let mut cmd = Command::new(if cfg!(windows) {
                    r"C:\Windows\explorer.exe"
                } else {
                    "/usr/bin/open"
                });
                if let Err(e) = cmd.arg(dir).spawn() {
                    self.note = e.to_string()
                }
            }
            if self.mode == Mode::Multi || self.mode == Mode::Home {
                if ui
                    .button(t(es, "Informe de sesión", "Session report"))
                    .clicked()
                {
                    self.note = self.report().unwrap_or_else(|e| e)
                }
            }
            if matches!(self.mode, Mode::Live | Mode::Multi) {
                if ui
                    .add_enabled(
                        self.scan.is_none(),
                        Button::new(t(es, "Buscar entradas", "Scan inputs")),
                    )
                    .clicked()
                {
                    self.search()
                }
                if self.mode == Mode::Multi {
                    if ui
                        .selectable_label(self.selected.is_none(), t(es, "Mosaico", "Grid"))
                        .clicked()
                    {
                        self.selected = None
                    }
                    if ui.button(t(es, "Conectar todas", "Connect all")).clicked() {
                        for i in 0..4 {
                            if self.slots[i].input.is_none() && !self.prefs.grid.ids[i].is_empty() {
                                self.toggle(i)
                            }
                        }
                    }
                    if ui
                        .button(if self.recordings[4].is_some() {
                            t(es, "Parar mosaico", "Stop grid")
                        } else {
                            t(es, "Grabar mosaico", "Record grid")
                        })
                        .clicked()
                    {
                        self.rec(4)
                    }
                    if ui
                        .button(if self.recordings[..4].iter().any(Option::is_some) {
                            t(es, "Parar MP4", "Stop MP4")
                        } else {
                            t(es, "Grabar pilotos", "Record pilots")
                        })
                        .clicked()
                    {
                        let stop = self.recordings[..4].iter().any(Option::is_some);
                        for i in 0..4 {
                            if self.recordings[i].is_some()
                                || (!stop && self.slots[i].source.frame().is_some())
                            {
                                self.rec(i)
                            }
                        }
                    }
                }
            }
        });
        if !self.note.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("×").clicked() {
                    self.note.clear()
                }
                ui.colored_label(COLORS[0], &self.note);
            });
        }
    }
    fn render(&mut self, ctx: &Context) {
        let es = self.prefs.es;
        if self.mode == Mode::Multi && !ctx.wants_keyboard_input() {
            for (i, key) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4]
                .into_iter()
                .enumerate()
            {
                if ctx.input(|s| s.key_pressed(key)) {
                    if ctx.input(|s| s.modifiers.alt || s.modifiers.shift) {
                        if self.sync.is_none() {
                            self.clock[i].mark(Instant::now())
                        }
                    } else {
                        self.selected = Some(i)
                    }
                }
            }
            if ctx.input(|s| s.key_pressed(Key::Escape)) {
                self.selected = None
            }
        }
        TopBottomPanel::top("top")
            .exact_height(60.)
            .show(ctx, |ui| self.top(ui));
        TopBottomPanel::bottom("bottom").show(ctx, |ui| {
            ui.add_space(6.);
            self.bottom(ui);
            ui.add_space(4.);
        });
        if self.pane != Pane::None {
            SidePanel::right("details")
                .default_width(310.)
                .min_width(290.)
                .show(ctx, |ui| {
                    ScrollArea::vertical().show(ui, |ui| self.options(ui));
                });
        }
        CentralPanel::default().show(ctx, |ui| match self.mode {
            Mode::Home => self.home(ui),
            Mode::Sim => {
                #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
                self.sim.ui(ui, es);
                #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
                ui.label(t(
                    es,
                    "Solo Mac con Apple Silicon",
                    "Apple Silicon Mac only",
                ));
            }
            _ => {
                let rows = if self.mode == Mode::Live { 1 } else { 4 };
                let (r, _) = ui.allocate_exact_size(
                    vec2(
                        ui.available_width(),
                        (ui.available_height() - rows as f32 * 39. - 14.).max(80.),
                    ),
                    Sense::hover(),
                );
                self.canvas(ui, r, false);
                ScrollArea::both().show(ui, |ui| {
                    if rows == 1 {
                        self.controls(ui, self.channel)
                    } else {
                        for i in 0..4 {
                            self.controls(ui, i)
                        }
                    }
                });
            }
        });
        self.windows(ctx);
    }
}
impl eframe::App for Studio {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.tick(ctx);
        self.render(ctx);
        #[cfg(feature = "ui-check")]
        self.check_view(ctx);
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        self.sim.stop();
        for r in self.recordings.iter().flatten() {
            r.stop()
        }
        for s in &self.slots {
            if let Some(w) = &s.input {
                w.stop()
            }
        }
        for r in &mut self.recordings {
            if let Some(w) = r.take() {
                let _ = w.join();
            }
        }
        for s in &mut self.slots {
            if let Some(w) = s.input.take() {
                let _ = w.join();
            }
        }
        for job in self.jobs.drain(..) {
            let _ = job.join();
        }
        #[cfg(not(feature = "ui-check"))]
        let _ = self.prefs.save();
    }
}

#[cfg(feature = "ui-check")]
impl Studio {
    // Capture only our own rendered framebuffer. Never use desktop capture.
    fn check_view(&mut self, ctx: &Context) {
        if let Ok(dir) = std::env::var("FPV_RACE_FIXTURES") {
            if self.stage == 0 {
                assert!(std::env::var_os("FPV_TEST_DIR").is_some());
                self.stage = 1;
                self.mode = Mode::Multi;
                self.prefs = Prefs {
                    es: true,
                    ..Default::default()
                };
                self.obs = true;
                self.board = true;
                for (i, s) in self.slots.iter_mut().enumerate() {
                    s.input = Some(engine::connect(
                        format!("demo:{dir}/channel-{}.h264", i + 1),
                        s.source.clone(),
                        self.prefs.profile,
                    ));
                }
                for i in 0..5 {
                    let feeds = if i < 4 {
                        vec![self.slots[i].source.clone()]
                    } else {
                        self.slots.iter().map(|s| s.source.clone()).collect()
                    };
                    self.recordings[i] = Some(engine::record(
                        feeds,
                        self.prefs.profile,
                        format!("Test-{i}"),
                        self.skips[i].clone(),
                    ));
                }
            } else if !self.busy() {
                eprintln!(
                    "Received {:?}, skipped {:?}, status {:?}",
                    self.slots.each_ref().map(|s| s.source.count.load(Relaxed)),
                    self.skips.each_ref().map(|v| v.load(Relaxed)),
                    self.note
                );
                ctx.send_viewport_cmd(ViewportCommand::Close)
            } else if self.slots[0].shown > 175 && self.stage == 1 {
                self.selected = Some(1);
                self.stage = 2;
            }
            return;
        }
        let Some(dir) = std::env::var_os("FPV_UI_DIR") else {
            return;
        };
        if self.stage == 0 {
            self.prefs = Prefs {
                es: true,
                ..Default::default()
            };
            self.stage = 1;
            ctx.request_repaint();
            return;
        }
        let shot = ctx.input(|state| {
            state.events.iter().find_map(|e| {
                if let Event::Screenshot {
                    image, user_data, ..
                } = e
                {
                    if user_data.data.as_ref()?.downcast_ref::<usize>() == Some(&self.stage) {
                        Some(image.clone())
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
        });
        if let Some(img) = shot {
            let rgba: Vec<u8> = img.pixels.iter().flat_map(|p| p.to_array()).collect();
            let p = std::path::PathBuf::from(dir).join(format!("studio-{}.png", self.stage));
            image::save_buffer(
                p,
                &rgba,
                img.width() as u32,
                img.height() as u32,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
            self.stage += 1;
            self.pane = Pane::None;
            match self.stage {
                2 => self.mode = Mode::Live,
                3 => {
                    self.mode = Mode::Multi;
                    self.selected = Some(0);
                }
                4 => {
                    self.pane = Pane::Obs;
                    self.obs = true;
                    self.board = true
                }
                5 => {
                    self.obs = false;
                    self.board = false;
                    self.mode = Mode::Sim
                }
                6 => {
                    self.mode = Mode::Multi;
                    self.pane = Pane::Timing;
                    self.prefs.es = false
                }
                7 => {
                    self.pane = Pane::Settings;
                    self.selected = None;
                }
                _ => ctx.send_viewport_cmd(ViewportCommand::Close),
            }
        } else {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::new(self.stage)))
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod video_tests {
    use super::*;
    #[test]
    fn staging_is_reused_and_pending_uploads_stay_immutable() {
        let mut pixels = vec![128; media::nv12::SIZE];
        pixels[..1920 * 1080].fill(16);
        let mut slot = None;
        let first = preview(&mut slot, &pixels, [960, 540], 2);
        assert_eq!(first.pixels.len(), 960 * 540);
        assert_eq!(first.pixels[0], Color32::BLACK);
        pixels[..1920 * 1080].fill(235);
        let next = preview(&mut slot, &pixels, [960, 540], 2);
        assert_eq!(next.pixels[0], Color32::WHITE);
        assert_eq!(first.pixels[0], Color32::BLACK);
        let ptr = next.pixels.as_ptr();
        drop(next);
        let last = preview(&mut slot, &pixels, [960, 540], 2);
        assert_eq!(ptr, last.pixels.as_ptr());
        let big = preview(&mut slot, &pixels, [1920, 1080], 1);
        assert_eq!(big.pixels.len(), 1920 * 1080);
    }
}
