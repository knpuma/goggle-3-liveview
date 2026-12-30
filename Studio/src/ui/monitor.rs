use super::*;

#[derive(Default)]
pub(super) struct Preflight {
    pub(super) rates: [recording::Rates; 5],
    previous: [(u64, u64, u64); 4],
    drops: [(u64, u64, u64); 4],
    stable: [u8; 4],
    last_grid: u64,
    grid_drops: u64,
}
impl Preflight {
    pub(super) fn reset_output(&mut self, i: usize) {
        self.rates[i].encoded = None;
    }
    pub fn reset(&mut self, i: usize) {
        self.rates[i] = recording::Rates::default();
        self.stable[i] = 0;
        self.drops[i] = (0, 0, 0);
        self.previous[i] = (0, 0, 0);
    }
    fn observe(&mut self, i: usize, live: bool, total: (u64, u64, u64)) {
        let (p, r, c) = self.previous[i];
        let (pp, rr, cc) = total;
        self.previous[i] = total;
        self.drops[i] = (
            pp.saturating_sub(p),
            rr.saturating_sub(r),
            cc.saturating_sub(c),
        );
        self.stable[i] = if !live || self.drops[i] != (0, 0, 0) {
            0
        } else {
            self.stable[i].saturating_add(1)
        };
    }
}
fn percent(value: Option<f64>) -> String {
    value.map_or_else(|| "—".into(), |n| format!("{n:.0}%"))
}
impl Studio {
    pub(super) fn refresh_check(&mut self) {
        for (i, s) in self.slots.iter().enumerate() {
            self.check.rates[i] = recording::Rates {
                source: s.source.bitrate(),
                fps: s.source.source_fps(),
                encoded: s.source.encoded_bitrate(),
            };
            let live = s.input.is_some() && s.fps > 0 && s.lost.is_none();
            self.check.observe(
                i,
                live,
                (
                    s.skip,
                    self.skips[i].load(Relaxed),
                    s.source.cuts.load(Relaxed),
                ),
            );
        }
        self.check.rates[4].encoded = engine::mosaic_bitrate();
        let grid = self.skips[4].load(Relaxed);
        self.check.grid_drops = grid.saturating_sub(self.check.last_grid);
        self.check.last_grid = grid;
    }
    fn selected_feed(&self, i: usize) -> bool {
        (self.mode == Mode::Multi || self.channel == i)
            && (self.slots[i].input.is_some() || !self.prefs.grid.ids[i].is_empty())
    }
    pub(super) fn resources(&mut self, ui: &mut Ui) {
        let es = self.prefs.es;
        let r = self.monitor.reading;
        ui.horizontal_wrapped(|ui|{
            if ui.selectable_label(self.pane==Pane::Performance,t(es,"Rendimiento","Performance")).clicked(){
                self.pane=if self.pane==Pane::Performance{Pane::None}else{Pane::Performance};
            }
            ui.monospace(format!("CPU {}    GPU {}    RAM {}",percent(r.cpu),percent(r.gpu),r.ram.map_or_else(||"—".into(),|n|format!("{n} MiB"))))
              .on_hover_text(t(es,"CPU y RAM de FPV Studio y sus procesos de vídeo. GPU del equipo. Pulsa Rendimiento para ver el diagnóstico.","FPV Studio and its video helpers use the displayed CPU and RAM. GPU is system-wide. Open Performance to see diagnostics."));
            let n=(0..4).filter(|&i|self.selected_feed(i)).count();
            let stable=(0..4).filter(|&i|self.selected_feed(i)&&self.check.stable[i]>=5 && self.slots[i].input.is_some()).count();
            if n>0{
                ui.separator();
                ui.colored_label(if stable==n {COLORS[0]}else{COLORS[2]},format!("{stable}/{n} {}",t(es,"estables","stable")));
            }
            if r.free.is_some_and(|v|v<2<<30) {ui.colored_label(RED,t(es,"Poco espacio","Low disk space"));}
        });
    }
    pub(super) fn performance(&mut self, ui: &mut Ui) {
        let es = self.prefs.es;
        let r = self.monitor.reading;
        ui.strong(t(es, "Antes de emitir", "Before streaming"));
        ui.small(t(es,"Conecta las entradas que vayas a usar. La comprobación se repite cada segundo. Una señal estable lleva 5 segundos sin cortes ni omisiones detectadas.","Connect the feeds you plan to use. Checks run every second. A stable feed has had no detected interruptions or skipped frames for 5 seconds."));
        if !(0..4).any(|i| self.selected_feed(i)) {
            ui.colored_label(
                COLORS[2],
                t(es, "Sin entradas asignadas", "No feeds assigned"),
            );
        }
        for (i, s) in self.slots.iter().enumerate() {
            if !self.selected_feed(i) {
                continue;
            }
            let (preview, record, cuts) = self.check.drops[i];
            let (color, status) = if s.input.is_none() {
                (DIM, t(es, "Desconectada", "Disconnected"))
            } else if s.lost.is_some() || s.fps == 0 || cuts > 0 {
                (RED, t(es, "Revisar señal", "Check signal"))
            } else if self.check.stable[i] >= 5 {
                (COLORS[0], t(es, "Estable", "Stable"))
            } else {
                (COLORS[2], t(es, "Comprobando", "Checking"))
            };
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.strong(if self.mode == Mode::Live {
                    "LiveView"
                } else {
                    &self.prefs.grid.names[i]
                });
                ui.colored_label(color, status);
                if s.input.is_some() {
                    ui.monospace(format!("{} fps", s.fps));
                }
            });
            if preview + record > 0 {
                ui.small(format!(
                    "{} · {} {preview} · REC {record}",
                    t(es, "Omisiones", "Skipped"),
                    t(es, "Vista", "View")
                ));
            }
            let rates = self.check.rates[i];
            if s.input.is_some() && (rates.fps.is_some() || rates.source.is_some()) {
                ui.horizontal_wrapped(|ui| {
                    ui.small(t(es, "Origen", "Source"));
                    if let Some(fps) = rates.fps {
                        ui.small(format!("{fps:.2} fps"));
                    }
                    if let Some(bits) = rates.source {
                        ui.small(format!("{:.1} Mb/s", bits as f64 / 1e6));
                    }
                });
            }
            if self.recordings[i].is_some() {
                self.recording_badge(ui, i, true);
            }
        }
        if self.recordings[4].is_some() {
            ui.separator();
            ui.strong(t(es, "Mosaico", "Grid"));
            self.recording_badge(ui, 4, true);
        }
        if self.recordings[4].is_some() && self.check.grid_drops > 0 {
            ui.colored_label(
                COLORS[2],
                format!(
                    "{} · {}",
                    t(es, "Saltos del mosaico", "Grid skips"),
                    self.check.grid_drops
                ),
            );
        }
        ui.separator();
        ui.strong(t(es, "Equipo", "Computer"));
        ui.small(t(es,"CPU del equipo usada por la app y sus procesos de vídeo. La RAM residente puede incluir memoria compartida. GPU global del equipo. El guion indica que no hay lectura.","CPU share of the app and its video processes. Resident memory can include shared pages. GPU covers the whole computer. A dash means no reading."));
        if r.cpu.is_some_and(|v| v >= 90.) || r.gpu.is_some_and(|v| v >= 95.) {
            ui.colored_label(
                COLORS[2],
                t(
                    es,
                    "Carga alta. Comprueba los fps con OBS en marcha.",
                    "High load. Check fps with OBS running.",
                ),
            );
        }
        if let Some(free) = r.free {
            ui.colored_label(
                if free < 2 << 30 { RED } else { Color32::WHITE },
                format!(
                    "{:.1} GiB {}",
                    free as f64 / 1073741824.,
                    t(es, "libres", "free")
                ),
            );
        } else {
            ui.small(t(
                es,
                "Espacio libre sin confirmar",
                "Free space unavailable",
            ));
        }
        self.storage_estimate(ui);
        #[cfg(windows)]
        if let Some(ok) = engine::decoder_acceleration() {
            ui.small(t(
                es,
                "Prueba de decodificación H.264",
                "H.264 decode check",
            ));
            ui.label(if ok {
                "D3D11VA"
            } else {
                t(
                    es,
                    "CPU · D3D11VA no disponible",
                    "CPU · D3D11VA unavailable",
                )
            });
        }
        let status = media::encoder_status();
        if !status.is_empty() {
            ui.small(t(
                es,
                "Último codificador detectado",
                "Last detected encoder",
            ));
            ui.label(status);
        }
        if self.mode == Mode::Multi {
            ui.separator();
            ui.small(t(es,"Prueba de grabación con cuatro señales simuladas y un mosaico. Desconecta las entradas primero.","Test recording four simulated feeds and a mosaic. Disconnect inputs first."));
            if ui
                .add_enabled(
                    !self.busy() && self.jobs.is_empty(),
                    Button::new(t(es, "Probar grabación", "Test recording")),
                )
                .clicked()
            {
                let p = self.prefs.profile;
                self.note = t(es, "Midiendo…", "Measuring…").into();
                self.jobs
                    .push(thread::spawn(move || crate::benchmark::run(p, es)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preflight_requires_five_clean_samples_after_each_interruption() {
        let mut p = Preflight::default();
        for _ in 0..5 {
            p.observe(0, true, (0, 0, 0));
        }
        assert_eq!(p.stable[0], 5);
        p.observe(0, true, (2, 1, 1));
        assert_eq!(p.stable[0], 0);
        assert_eq!(p.drops[0], (2, 1, 1));
        p.observe(0, true, (2, 1, 1));
        assert_eq!(p.stable[0], 1);
        p.observe(0, false, (2, 1, 1));
        assert_eq!(p.stable[0], 0);
        p.reset(0);
        assert_eq!(p.previous[0], (0, 0, 0));
    }
}
