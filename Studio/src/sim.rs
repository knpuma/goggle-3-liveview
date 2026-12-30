//! SimView sender for Apple Silicon and Windows. Each platform provides
//! its own capture and codec backends. Screen capture, hardware H.264,
//! local diagnostics, the monitor and the Eyepiece client run in FPV Studio.
#[cfg_attr(windows, path = "sim/codec_win.rs")]
#[cfg_attr(not(windows), path = "sim/codec.rs")]
mod codec;
#[cfg(any(not(windows), test))]
#[path = "sim/link.rs"]
mod link;
#[cfg_attr(windows, path = "sim/screen_win.rs")]
#[cfg_attr(not(windows), path = "sim/screen.rs")]
mod screen;
#[cfg(windows)]
#[path = "sim/windows_usb.rs"]
mod windows_usb;
use eframe::egui;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    Encoder,
    Source,
    Usb,
    #[cfg(windows)]
    Missing,
    #[cfg(windows)]
    Changed,
    #[cfg(windows)]
    Starting,
    #[cfg(windows)]
    Interface,
    #[cfg(windows)]
    Multiple,
    #[cfg(windows)]
    Receiver,
    #[cfg(windows)]
    Authorization,
    Timeout,
    Permission,
}
struct Stats {
    epoch: Instant,
    sent: u64,
    bytes: u64,
    received: u64,
    dropped: u32,
    missed: u64,
    ms: f32,
    #[cfg(windows)]
    phase: windows_usb::Phase,
    connected: bool,
    disconnected: bool,
    pending: VecDeque<u64>,
    last: Option<Instant>,
    preview: Option<egui::ColorImage>,
}
impl Default for Stats {
    fn default() -> Self {
        Self {
            epoch: Instant::now(),
            sent: 0,
            bytes: 0,
            received: 0,
            dropped: 0,
            missed: 0,
            ms: 0.,
            #[cfg(windows)]
            phase: Default::default(),
            connected: false,
            disconnected: false,
            pending: VecDeque::with_capacity(512),
            last: None,
            preview: None,
        }
    }
}
impl Stats {
    fn issue(&mut self) -> u64 {
        let pts = self.epoch.elapsed().as_micros() as u64;
        if self.pending.len() >= 512 {
            self.pending.pop_front();
        }
        self.pending.push_back(pts);
        pts
    }
    fn confirm(&mut self, pts: u64, ms: f32, dropped: u32) {
        if let Some(i) = self.pending.iter().position(|&p| p == pts) {
            self.pending.remove(i);
            let now = self.epoch.elapsed().as_micros() as u64;
            if now >= pts && now - pts < 4_000_000 {
                self.received += 1;
                self.ms = ms;
                self.dropped = dropped;
                self.last = Some(Instant::now())
            }
        }
    }
    fn sent(&mut self, size: usize) {
        self.sent += 1;
        self.bytes += size as u64;
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Mode {
    #[default]
    Window,
    Desktop,
    Pattern,
    Local,
}
#[derive(Clone)]
struct Settings {
    mode: Mode,
    selected: Option<screen::Window>,
    fps: i32,
    mbps: i32,
    cursor: bool,
    preview: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Window,
            selected: None,
            fps: 60,
            mbps: 40,
            cursor: true,
            preview: true,
        }
    }
}

fn run(cfg: Settings, stats: Arc<Mutex<Stats>>, stop: Arc<AtomicBool>) -> Result<(), Fault> {
    let local = cfg.mode == Mode::Local;
    let simulated = matches!(cfg.mode, Mode::Pattern | Mode::Local);
    if cfg.mode == Mode::Window && cfg.selected.is_none() {
        return Err(Fault::Source);
    }
    let mut link = if local {
        None
    } else {
        #[cfg(not(windows))]
        let output = link::Link::open(stats.clone())?;
        #[cfg(windows)]
        let output = windows_usb::Output::open(stats.clone(), &stop)?;
        Some(output)
    };
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let mut decoder = codec::Decoder::new();
    let fps = if simulated { 100 } else { cfg.fps };
    let mut encoder = codec::Encoder::new(fps, cfg.mbps * 1_000_000)?;
    let capture = if simulated {
        None
    } else {
        let source = if cfg.mode == Mode::Window {
            cfg.selected.as_ref()
        } else {
            None
        };
        Some(screen::Screen::start(source, fps, cfg.cursor)?)
    };
    let mut raw = vec![];
    let mut packet = vec![];
    let start = Instant::now();
    let mut next = start;
    let mut preview = start;
    let mut tick = 0;
    let period = Duration::from_secs_f64(1.0 / fps as f64);
    while !stop.load(Ordering::Acquire) {
        {
            #[cfg(windows)]
            if let Some(output) = link.as_mut() {
                output.poll()?;
            }
            let snapshot = stats.lock().unwrap();
            if snapshot.disconnected {
                return Err(Fault::Usb);
            }
            if snapshot.last.unwrap_or(start).elapsed() > Duration::from_secs(18) {
                return Err(Fault::Timeout);
            }
        }
        while let Some(sample) = encoder.next()? {
            if stop.load(Ordering::Acquire) {
                return Ok(());
            }
            let sync = codec::unit(&sample, &mut raw, &mut packet)?;
            if let Some(output) = link.as_mut() {
                output.frame(&packet, sync)?;
            } else {
                let t = Instant::now();
                decoder.decode(&sample)?;
                let mut meter = stats.lock().unwrap();
                meter.sent(packet.len());
                #[cfg(windows)]
                {
                    if decoder.decoded() <= meter.received {
                        continue;
                    }
                    meter.received = decoder.decoded();
                }
                #[cfg(not(windows))]
                {
                    meter.received += 1;
                }
                meter.ms = t.elapsed().as_secs_f32() * 1000.;
                meter.last = Some(Instant::now());
            }
        }
        let frame = if let Some(source) = &capture {
            let lost = source.dropped();
            if lost > 0 {
                stats.lock().unwrap().missed += lost;
            }
            source.frame()?
        } else {
            if let Some(delay) = next.checked_duration_since(Instant::now()) {
                thread::sleep(delay)
            }
            next = (next + period).max(Instant::now());
            tick += 1;
            Some(codec::Surface::pattern(tick)?)
        };
        if let Some(frame) = frame {
            if stop.load(Ordering::Acquire) {
                break;
            }
            if !encoder.submit(&frame, start.elapsed().as_micros() as i64)? {
                stats.lock().unwrap().missed += 1;
            }
            if cfg.preview && !stop.load(Ordering::Acquire) && Instant::now() >= preview {
                preview = Instant::now() + Duration::from_millis(125);
                let image = frame.preview();
                let mut state = stats.lock().unwrap();
                if !stop.load(Ordering::Acquire) {
                    state.preview = image;
                }
            }
        }
    }
    Ok(())
}

#[derive(Default)]
pub struct Sim {
    cfg: Settings,
    options: Vec<screen::Window>,
    lookup: Option<thread::JoinHandle<Result<Vec<screen::Window>, Fault>>>,
    worker: Option<thread::JoinHandle<Result<(), Fault>>>,
    stop: Arc<AtomicBool>,
    stats: Arc<Mutex<Stats>>,
    fault: Option<Fault>,
    texture: Option<egui::TextureHandle>,
    history: VecDeque<[f32; 3]>,
    prior: Option<(Instant, [u64; 3])>,
    ms: f32,
    loss: u64,
    elapsed: u64,
    live: bool,
}
fn t(es: bool, a: &'static str, b: &'static str) -> &'static str {
    if es { a } else { b }
}
const MINT: egui::Color32 = egui::Color32::from_rgb(94, 240, 207);
const LIME: egui::Color32 = egui::Color32::from_rgb(217, 250, 71);
const RED: egui::Color32 = egui::Color32::from_rgb(255, 106, 108);
const DARK: egui::Color32 = egui::Color32::from_rgb(16, 18, 21);
impl Fault {
    fn message(self, es: bool) -> &'static str {
        match self {
            #[cfg(windows)]
            Self::Permission => t(
                es,
                "Windows ha bloqueado la captura. Revisa los permisos de captura de pantalla.",
                "Windows blocked capture. Check screen capture permissions.",
            ),
            #[cfg(not(windows))]
            Self::Permission => t(
                es,
                "Autoriza la grabación de pantalla para FPV Studio en Privacidad y seguridad y vuelve a abrir la aplicación.",
                "Allow Screen Recording for FPV Studio in Privacy & Security, then reopen the app.",
            ),
            #[cfg(windows)]
            Self::Missing => t(
                es,
                "No se detectaron las Goggles 3. Enciéndelas y comprueba el cable USB de datos.",
                "Goggles 3 not detected. Power them on and check the USB data cable.",
            ),
            #[cfg(windows)]
            Self::Changed => t(
                es,
                "Han cambiado las gafas o el puerto USB. Se canceló el envío.",
                "The headset or USB port changed. Streaming cancelled.",
            ),
            #[cfg(windows)]
            Self::Starting => t(
                es,
                "El receptor no terminó de arrancar. No se envió vídeo.",
                "The receiver did not finish starting. No video was sent.",
            ),
            #[cfg(windows)]
            Self::Interface => t(
                es,
                "Gafas detectadas. No se ha encontrado una interfaz ADB o PC Display compatible.",
                "Goggles detected. No compatible ADB or PC Display interface found.",
            ),
            #[cfg(windows)]
            Self::Multiple => t(
                es,
                "Conecta solo unas Goggles 3 para enviar vídeo.",
                "Connect only one pair of Goggles 3 to stream video.",
            ),
            #[cfg(windows)]
            Self::Receiver => t(
                es,
                "No hay un receptor compatible disponible. SimView necesita PC Display instalado o Eyepiece v1 activo en las gafas.",
                "No compatible receiver available. SimView requires PC Display installed or Eyepiece v1 running on the goggles.",
            ),
            #[cfg(windows)]
            Self::Authorization => t(
                es,
                "Las gafas requieren autorización USB. No se ha enviado vídeo.",
                "The goggles require USB authorization. No video was sent.",
            ),
            Self::Usb => t(
                es,
                "No se pudo conectar al receptor Eyepiece. Comprueba el cable y prepara el receptor USB.",
                "Cannot reach the Eyepiece receiver. Check your cable and prepare the USB receiver.",
            ),
            #[cfg(windows)]
            Self::Encoder => t(
                es,
                "Media Foundation no pudo procesar H.264. Cierra otras grabaciones y comprueba los componentes multimedia.",
                "Media Foundation could not process H.264. Close other recordings and check Windows media features.",
            ),
            #[cfg(not(windows))]
            Self::Encoder => t(
                es,
                "VideoToolbox no pudo procesar la imagen. Cierra otras grabaciones y vuelve a intentarlo.",
                "VideoToolbox could not process the frame. Close other recordings and try again.",
            ),
            Self::Source => t(
                es,
                "La ventana ya no está disponible. Actualiza la lista y selecciona otra fuente.",
                "The window is unavailable. Refresh the list and choose a source.",
            ),
            Self::Timeout => t(
                es,
                "El receptor no ha confirmado ninguna imagen en 18 segundos. Revisa la conexión.",
                "No frames were confirmed in 18 seconds. Check the connection.",
            ),
        }
    }
}
impl Sim {
    fn begin(&mut self) {
        if self.worker.is_some() {
            return;
        }
        self.fault = None;
        self.history.clear();
        self.texture = None;
        self.stop = Arc::new(AtomicBool::new(false));
        self.stats = Arc::default();
        self.ms = 0.;
        self.loss = 0;
        self.elapsed = 0;
        self.live = false;
        self.prior = Some((Instant::now(), [0; 3]));
        let cfg = self.cfg.clone();
        let stats = self.stats.clone();
        let stop = self.stop.clone();
        self.worker = Some(thread::spawn(move || run(cfg, stats, stop)));
    }
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.live = false;
        self.texture = None;
        self.stats.lock().unwrap().preview = None;
    }
    fn poll(&mut self, ui: &mut egui::Ui) {
        if self.lookup.as_ref().is_some_and(|t| t.is_finished()) {
            match self
                .lookup
                .take()
                .unwrap()
                .join()
                .unwrap_or(Err(Fault::Source))
            {
                Ok(v) => {
                    if !v.iter().any(|w| Some(w) == self.cfg.selected.as_ref()) {
                        self.cfg.selected = None
                    }
                    self.options = v;
                    self.fault = None;
                }
                Err(e) => self.fault = Some(e),
            }
        }
        if self.worker.as_ref().is_some_and(|t| t.is_finished()) {
            let result = self
                .worker
                .take()
                .unwrap()
                .join()
                .unwrap_or(Err(Fault::Encoder));
            if !self.stop.load(Ordering::Acquire) {
                self.fault = result.err()
            }
            self.live = false;
            self.texture = None;
        }
        if self.worker.is_some() || self.lookup.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        if self.worker.is_none() || self.stop.load(Ordering::Acquire) {
            return;
        }
        let mut s = self.stats.lock().unwrap();
        self.live = s.last.is_some_and(|t| t.elapsed() < Duration::from_secs(4));
        self.ms = s.ms;
        self.loss = s.missed + s.dropped as u64;
        self.elapsed = s.epoch.elapsed().as_secs();
        if let Some((then, old)) = self.prior {
            let elapsed = then.elapsed().as_secs_f32();
            if elapsed >= 1. {
                let now = [s.sent, s.received, s.bytes];
                if self.history.len() == 300 {
                    self.history.pop_front();
                }
                self.history.push_back([
                    (now[0] - old[0]) as f32 / elapsed,
                    (now[1] - old[1]) as f32 / elapsed,
                    (now[2] - old[2]) as f32 * 8. / 1_000_000. / elapsed,
                ]);
                self.prior = Some((Instant::now(), now));
            }
        }
        let image = s.preview.take();
        drop(s);
        if let Some(image) = image {
            if let Some(texture) = &mut self.texture {
                texture.set(image, egui::TextureOptions::LINEAR)
            } else {
                self.texture = Some(ui.ctx().load_texture(
                    "sim-monitor",
                    image,
                    egui::TextureOptions::LINEAR,
                ))
            }
        }
    }
    fn controls(&mut self, ui: &mut egui::Ui, es: bool) {
        let busy = self.worker.is_some();
        let l = |a, b| t(es, a, b);
        ui.heading(l("Fuente de vídeo", "Video source"));
        ui.add_space(6.);
        ui.add_enabled_ui(!busy && self.lookup.is_none(), |ui| {
            let previous = self.cfg.mode;
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.cfg.mode, Mode::Window, l("Ventana", "Window"));
                ui.selectable_value(&mut self.cfg.mode, Mode::Desktop, l("Pantalla", "Screen"));
                ui.selectable_value(
                    &mut self.cfg.mode,
                    Mode::Pattern,
                    l("Patrón USB", "USB pattern"),
                );
                ui.selectable_value(
                    &mut self.cfg.mode,
                    Mode::Local,
                    l("Prueba local", "Local test"),
                );
            });
            if previous != self.cfg.mode {
                self.fault = None;
                self.ms = 0.;
                self.elapsed = 0;
                self.loss = 0;
                self.history.clear();
            }
            ui.add_space(8.);
            match self.cfg.mode {
                Mode::Window => {
                    if ui.button(l("Buscar ventanas", "Find windows")).clicked() {
                        self.lookup = Some(thread::spawn(screen::windows));
                    }
                    let name = self
                        .cfg
                        .selected
                        .as_ref()
                        .map(|w| w.name.as_str())
                        .unwrap_or(l("Elige el simulador", "Select your simulator"));
                    egui::ComboBox::from_id_salt("sim-window")
                        .selected_text(name)
                        .width(ui.available_width())
                        .truncate()
                        .show_ui(ui, |ui| {
                            for w in &self.options {
                                ui.push_id(w.id, |ui| {
                                    ui.selectable_value(
                                        &mut self.cfg.selected,
                                        Some(w.clone()),
                                        &w.name,
                                    );
                                });
                            }
                        });
                    ui.small(l(
                        "Solo se comparte la ventana elegida.",
                        "Only the selected window is shared.",
                    ));
                }
                Mode::Desktop => {
                    ui.colored_label(LIME, l(
                        "Se compartirá toda la pantalla principal, incluidas las notificaciones.",
                        "Your entire main display, including notifications, will be shared.",
                    ));
                }
                Mode::Pattern => {
                    ui.label(l(
                        "Envía una señal de prueba a las gafas sin compartir la pantalla.",
                        "Send a test signal to the goggles without sharing your screen.",
                    ));
                }
                Mode::Local => {
                    ui.label(l(
                        "El equipo codifica y decodifica un patrón de prueba sin conectar las gafas.",
                        "Your computer encodes and decodes a test pattern without the goggles.",
                    ));
                }
            }
            ui.add_space(10.);
            ui.separator();
            ui.label(egui::RichText::new(if cfg!(windows) { "H.264   /   1080p   /   Media Foundation" } else { "H.264   /   1080p   /   VideoToolbox" }).strong());
            if matches!(self.cfg.mode, Mode::Window | Mode::Desktop) {
                ui.horizontal(|ui| {
                    for fps in [30, 60, 100] {
                        ui.selectable_value(&mut self.cfg.fps, fps, format!("{fps} fps"));
                    }
                });
                ui.checkbox(
                    &mut self.cfg.cursor,
                    l("Incluir el cursor", "Include cursor"),
                );
            }
            ui.add(egui::Slider::new(&mut self.cfg.mbps, 8..=40).suffix(" Mb/s"));
            ui.checkbox(&mut self.cfg.preview, l("Vista previa", "Show preview"));
        });
        ui.add_space(12.);
        let stopping = busy && self.stop.load(Ordering::Acquire);
        let ready = self.cfg.mode != Mode::Window || self.cfg.selected.is_some();
        let label = if stopping {
            l("Deteniendo…", "Stopping…")
        } else if busy {
            l("Detener", "Stop")
        } else if self.cfg.mode == Mode::Local {
            l("Iniciar prueba", "Run test")
        } else {
            l("Transmitir", "Start streaming")
        };
        let button = egui::Button::new(egui::RichText::new(label).size(17.).strong().color(DARK))
            .fill(if busy { RED } else { LIME })
            .min_size(egui::vec2(ui.available_width(), 42.));
        if ui
            .add_enabled(
                !stopping && self.lookup.is_none() && (busy || ready),
                button,
            )
            .clicked()
        {
            if busy { self.stop() } else { self.begin() }
        }
        #[cfg(windows)]
        if busy && !stopping && self.cfg.mode != Mode::Local {
            let (connected, phase) = {
                let stats = self.stats.lock().unwrap();
                (stats.connected, stats.phase)
            };
            if !connected {
                ui.horizontal_wrapped(|ui| {
                    ui.spinner();
                    ui.label(phase.label(es));
                });
            }
        }
        if self.lookup.is_some() {
            ui.spinner();
        }
        if let Some(fault) = self.fault {
            ui.colored_label(RED, fault.message(es));
            #[cfg(not(windows))]
            if fault == Fault::Permission
                && ui.button(l("Abrir privacidad", "Open Privacy")).clicked()
            {
                let _ = std::process::Command::new("/usr/bin/open")
                    .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
                    .status();
            }
        }
        if self.cfg.mode != Mode::Local {
            ui.add_space(12.);
            ui.separator();
            egui::CollapsingHeader::new(l("Conexión USB y primer uso", "USB setup and first use"))
                .default_open(true)
                .show(ui, |ui| {
                    #[cfg(windows)]
                    {
                        ui.label(l("Pulsa Transmitir. SimView espera hasta 18 segundos a que aparezcan las gafas por USB y conecta con el receptor.", "Select Start streaming. SimView waits up to 18 seconds for the USB goggles and connects to the receiver."));
                        ui.small(l("Requiere PC Display en las gafas o Eyepiece v1 activo por ADB. Solo para simulación, nunca en vuelo.", "Requires PC Display on the goggles or Eyepiece v1 running over ADB. For simulation only, never in flight."));
                        ui.collapsing(l("Licencias USB", "USB licenses"), |ui| {
                            ui.small("Eyepiece © Zuim · AGPL-3.0-or-later");
                            ui.hyperlink_to("toolya — https://toolya.dev", "https://toolya.dev");
                            ui.small("natartos © grom-labs · AGPL-3.0");
                        });
                    }
                    #[cfg(not(windows))]
                    ui.label(l("Conecta unas DJI Goggles 3 por USB. El receptor Eyepiece debe estar activo.", "Connect one pair of DJI Goggles 3 over USB. Eyepiece must be active."));
                    #[cfg(not(windows))]
                    {
                    ui.small(l(
                        "SimView 0.3.3 instala el receptor en las gafas al iniciar una transmisión. La instalación modifica las gafas.",
                        "SimView 0.3.3 installs the receiver on the goggles when you start streaming. Installation changes the goggles.",
                    ));
                    let button = egui::Button::new(l("Preparar receptor USB", "Prepare USB receiver"));
                    if ui.add_enabled(!busy, button).clicked() {
                        let opened = link::helper().is_some_and(|p| {
                            std::process::Command::new("/usr/bin/open")
                                .arg(p)
                                .status()
                                .is_ok_and(|s| s.success())
                        });
                        if !opened {
                            self.fault = Some(Fault::Usb)
                        }
                    }
                    }
                });
        }
    }
    fn monitor(&self, ui: &mut egui::Ui, es: bool) {
        let l = |a, b| t(es, a, b);
        let local = self.cfg.mode == Mode::Local;
        let state = if self.worker.is_none() {
            l("En espera", "Standby")
        } else if self.stop.load(Ordering::Acquire) {
            l("Deteniendo…", "Stopping…")
        } else if !self.live {
            l("Esperando imagen", "Waiting for picture")
        } else if local {
            l("Prueba local", "Local test")
        } else {
            l("Imagen confirmada", "Picture confirmed")
        };
        ui.horizontal(|ui| {
            if !local && self.worker.is_some() {
                let connected = self.stats.lock().unwrap().connected;
                ui.colored_label(
                    if connected {
                        MINT
                    } else {
                        egui::Color32::LIGHT_GRAY
                    },
                    if connected {
                        l("USB conectado", "USB connected")
                    } else {
                        l("Conectando…", "Connecting…")
                    },
                );
                ui.separator();
            }
            ui.colored_label(
                if self.live {
                    MINT
                } else {
                    egui::Color32::LIGHT_GRAY
                },
                state,
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.monospace(format!(
                    "{:02}:{:02}:{:02}",
                    self.elapsed / 3600,
                    self.elapsed / 60 % 60,
                    self.elapsed % 60
                ));
            });
        });
        let width = ui.available_width();
        let (r, _) =
            ui.allocate_exact_size(egui::vec2(width, width * 9. / 16.), egui::Sense::hover());
        ui.painter()
            .rect_filled(r, 6., egui::Color32::from_rgb(5, 7, 9));
        if let Some(tex) = &self.texture {
            ui.painter().image(
                tex.id(),
                r,
                egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)),
                egui::Color32::WHITE,
            );
        } else {
            let label = if self.cfg.preview {
                l("Vista previa", "Preview")
            } else {
                l("Vista previa desactivada", "Preview disabled")
            };
            ui.painter().text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(17.),
                egui::Color32::GRAY,
            );
        }
        ui.add_space(8.);
        let rate = self.history.back().copied().unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(LIME, format!("TX {:.1} fps", rate[0]));
            ui.colored_label(MINT, format!("RX {:.1} fps", rate[1]));
            ui.label(format!("{:.1} Mb/s", rate[2]));
            ui.label(format!(
                "{} {:.1} ms",
                if local {
                    l("Decodificación", "Decode")
                } else {
                    l("Receptor", "Receiver")
                },
                self.ms
            ));
            ui.label(format!("{} {}", l("Descartados", "Dropped"), self.loss));
        });
        let (r, _) = ui.allocate_exact_size(egui::vec2(width, 75.), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 4., DARK);
        for i in 1..4 {
            p.hline(
                r.x_range(),
                r.top() + r.height() * i as f32 / 4.,
                egui::Stroke::new(1.0_f32, egui::Color32::from_gray(42)),
            );
        }
        for (idx, color) in [LIME, MINT].into_iter().enumerate() {
            let points = self
                .history
                .iter()
                .rev()
                .take(61)
                .enumerate()
                .map(|(i, v)| {
                    egui::pos2(
                        r.right() - (i as f32 / 60.) * width,
                        r.bottom() - (v[idx] / 110.).clamp(0., 1.) * r.height(),
                    )
                })
                .collect();
            p.add(egui::Shape::line(points, egui::Stroke::new(1.5_f32, color)));
        }
        ui.small(if local {
            l(
                "TX Codificados    RX Decodificados en el equipo    ·    60 s",
                "TX Encoded    RX Decoded locally    ·    60 s",
            )
        } else {
            l(
                "TX Enviados    RX Confirmados en las gafas    ·    60 s",
                "TX Sent    RX Confirmed by goggles    ·    60 s",
            )
        });
    }
    pub fn ui(&mut self, ui: &mut egui::Ui, es: bool) {
        self.poll(ui);
        egui::ScrollArea::vertical()
            .id_salt("sim-body")
            .show(ui, |ui| {
                let w = ui.available_width();
                if w > 720. {
                    let side = (w * 0.32).clamp(304., 415.);
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2((w - side - 22.).min(1140.), 0.),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| self.monitor(ui, es),
                        );
                        ui.add_space(8.);
                        ui.allocate_ui_with_layout(
                            egui::vec2(side, 0.),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| self.controls(ui, es),
                        );
                    });
                } else {
                    self.controls(ui, es);
                    ui.add_space(16.);
                    self.monitor(ui, es)
                }
            });
    }
}
impl Drop for Sim {
    fn drop(&mut self) {
        self.stop();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_and_old_receipts_do_not_confirm() {
        let mut stats = Stats::default();
        let initial = stats.issue();
        stats.epoch = Instant::now() - Duration::from_secs(5);
        stats.confirm(initial, 1., 0);
        assert_eq!(stats.received, 0);
        let good = stats.issue();
        stats.confirm(good, 2., 4);
        stats.confirm(good, 2., 4);
        assert_eq!(stats.received, 1);
        for _ in 0..800 {
            stats.issue();
        }
        assert_eq!(stats.pending.len(), 512);
    }
    #[test]
    fn local_simview_stops_and_restarts() {
        let mut sim = Sim::default();
        sim.cfg.mode = Mode::Local;
        for _ in 0..2 {
            sim.begin();
            let until = Instant::now() + Duration::from_secs(5);
            while Instant::now() < until && sim.stats.lock().unwrap().received < 5 {
                thread::sleep(Duration::from_millis(10));
            }
            sim.stop();
            sim.worker.take().unwrap().join().unwrap().unwrap();
            assert!(sim.stats.lock().unwrap().received >= 5);
        }
    }
    #[test]
    fn render_modes_in_english_and_spanish() {
        let ctx = egui::Context::default();
        let mut sim = Sim::default();
        for es in [true, false] {
            for mode in [Mode::Window, Mode::Desktop, Mode::Local, Mode::Pattern] {
                sim.cfg.mode = mode;
                for width in [600., 1240.] {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 780.),
                        )),
                        ..Default::default()
                    };
                    let output = ctx.run(input, |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| sim.ui(ui, es));
                    });
                    assert!(!output.shapes.is_empty());
                }
            }
        }
    }
}
