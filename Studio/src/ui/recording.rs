use super::*;
use engine::Profile;

pub(super) fn choose_mode(ui: &mut Ui, p: &mut Profile, es: bool) {
    let mut mode = (p.direct, p.hevc);
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut mode, (true, false), t(es, "Automático", "Automatic"));
        ui.selectable_value(&mut mode, (false, false), "H.264");
        ui.selectable_value(&mut mode, (false, true), "H.265");
    });
    (p.direct, p.hevc) = mode;
    if p.direct {
        ui.small(t(es,
            "Recomendado. Conserva el H.264 original de las DJI compatibles y busca un fotograma clave en los últimos 3 s. Si la copia falla, codifica en H.264.",
            "Recommended. Keeps compatible DJI H.264 video and looks back up to 3 s for a keyframe. If copying fails, switches to H.264 encoding."));
        ui.label(t(es, "Calidad al codificar", "Encoding quality"))
            .on_hover_text(t(
                es,
                "Se aplica al mosaico, las capturadoras, RTSP y las pistas sin copia directa.",
                "Applies to the grid, capture devices, RTSP and tracks without direct copy.",
            ));
    } else {
        ui.small(t(
            es,
            "Codifica todas las pistas con la calidad elegida.",
            "Encodes all tracks at the selected quality.",
        ));
    }
}

// Read once per second with the diagnostics. Never query disk space on the UI thread.
#[derive(Clone, Copy, Default)]
pub(super) struct Rates {
    pub source: Option<u64>,
    pub fps: Option<f64>,
    pub encoded: Option<u64>,
}
impl Rates {
    fn output(self, method: Option<&str>, target: u32) -> (u64, bool) {
        let measured = match method {
            Some("copy" | "wait") => self.source,
            Some(_) => self.encoded,
            None => None,
        };
        match measured {
            Some(n) if n > 0 => (n, true),
            _ => (target as u64, false),
        }
    }
}

impl Studio {
    pub(super) fn record_buttons(&mut self, ui: &mut Ui) {
        let es = self.prefs.es;
        let active = self.recordings.iter().any(Option::is_some);
        let pilots = self.recordings[..4].iter().any(Option::is_some);
        let grid = self.recordings[4].is_some();
        let ready = self.slots.iter().any(|s| s.input.is_some() && s.shown > 0);
        if ui
            .add_enabled(
                active || ready,
                Button::new(
                    RichText::new(if active {
                        t(es, "Parar todo", "Stop all")
                    } else {
                        t(es, "Grabar todo", "Record all")
                    })
                    .strong()
                    .color(if active { RED } else { LIME }),
                ),
            )
            .on_hover_text(if active {
                t(
                    es,
                    "Finaliza todas las grabaciones.",
                    "Finish all recordings.",
                )
            } else {
                t(
                    es,
                    "Inicia los pilotos con señal y el mosaico con un reloj común.",
                    "Start live pilots and the grid with a shared clock.",
                )
            })
            .clicked()
        {
            if active {
                for job in self.recordings.iter().flatten() {
                    job.stop();
                }
                for slot in &mut self.slots {
                    slot.auto = false;
                }
            } else {
                self.record_group(true);
            }
        }
        if ui
            .add_enabled(
                grid || ready,
                Button::new(if grid {
                    t(es, "Parar mosaico", "Stop grid")
                } else {
                    t(es, "Grabar mosaico", "Record grid")
                }),
            )
            .clicked()
        {
            self.rec(4);
        }
        if ui
            .add_enabled(
                pilots || ready,
                Button::new(if pilots {
                    t(es, "Parar pilotos", "Stop pilots")
                } else {
                    t(es, "Grabar pilotos", "Record pilots")
                }),
            )
            .clicked()
        {
            if pilots {
                for job in self.recordings[..4].iter().flatten() {
                    job.stop();
                }
            } else {
                self.record_group(false);
            }
        }
    }
    fn record_group(&mut self, grid: bool) {
        let epoch = Instant::now();
        for i in 0..4 {
            if self.slots[i].input.is_some() && self.slots[i].source.frame().is_some() {
                self.rec_at(i, epoch);
            }
        }
        if grid {
            self.rec_at(4, epoch);
        }
    }
    fn method(&self, i: usize) -> Option<&'static str> {
        self.recordings[i].as_ref()?;
        if i == 4 {
            Some(if self.recording_profiles[i].hevc {
                "hevc"
            } else {
                "h264"
            })
        } else {
            self.slots[i].source.record_method()
        }
    }
    pub(super) fn recording_badge(&self, ui: &mut Ui, i: usize, detail: bool) {
        let es = self.prefs.es;
        let (label, color, explanation) = match self.method(i) {
            Some("copy") => (
                t(es, "Copia", "Copy"),
                LIME,
                t(
                    es,
                    "H.264 original sin recodificar",
                    "Original H.264 without re-encoding",
                ),
            ),
            Some("fallback") => (
                t(es, "Respaldo", "Fallback"),
                COLORS[2],
                t(
                    es,
                    "Copia interrumpida o no disponible. Codificando en H.264.",
                    "Copy interrupted or unavailable. Encoding H.264.",
                ),
            ),
            Some("h264") => (
                "H.264",
                COLORS[0],
                t(es, "Codificando en H.264", "Encoding H.264"),
            ),
            Some("hevc") => (
                "H.265",
                COLORS[0],
                t(es, "Codificando en H.265", "Encoding H.265"),
            ),
            _ => (
                t(es, "Espera", "Waiting"),
                COLORS[2],
                t(es, "Preparando la grabación", "Preparing recording"),
            ),
        };
        if detail {
            ui.colored_label(color, explanation);
        } else {
            ui.colored_label(color, label).on_hover_text(explanation);
        }
    }
    pub(super) fn storage_estimate(&self, ui: &mut Ui) {
        let es = self.prefs.es;
        let active = self.recordings.iter().any(Option::is_some);
        let mut count = 0;
        let mut bps = 0u64;
        let mut measured = 0;
        for i in 0..5 {
            let rates = self.check.rates[i];
            let (method, profile) = if active {
                if self.recordings[i].is_none() {
                    continue;
                }
                (self.method(i), self.recording_profiles[i])
            } else {
                if i == 4 {
                    if count == 0 || self.mode != Mode::Multi {
                        continue;
                    }
                } else if (self.mode != Mode::Multi && i != self.channel)
                    || self.slots[i].input.is_none()
                {
                    continue;
                }
                let p = self.prefs.profile;
                ((i < 4 && p.direct && !p.hevc).then_some("copy"), p)
            };
            let (rate, actual) = rates.output(method, profile.bitrate());
            count += 1;
            measured += usize::from(actual);
            bps = bps.saturating_add(rate);
        }
        if count == 0 {
            return;
        }
        ui.separator();
        ui.strong(if active {
            t(es, "Grabaciones en curso", "Active recordings")
        } else if self.mode == Mode::Multi {
            t(es, "Previsión con mosaico", "Estimate with grid")
        } else {
            t(es, "Previsión de grabación", "Recording estimate")
        });
        let mbps = bps as f64 / 1e6;
        ui.label(format!(
            "{count} MP4  ·  {mbps:.1} Mb/s  ·  {:.1} GB/h",
            mbps * 0.45
        ));
        if let Some(min) = self
            .monitor
            .reading
            .free
            .and_then(|free| crate::benchmark::remaining(free, bps))
        {
            ui.colored_label(
                if min < 10 { RED } else { LIME },
                format!(
                    "≈ {} h {:02} min {}",
                    min / 60,
                    min % 60,
                    t(es, "disponibles", "left")
                ),
            );
        }
        ui.small(format!("{measured}/{count} {} · {}", t(es, "tasas medidas", "measured rates"), t(es, "Reserva de 1 GiB", "1 GiB reserve")))
            .on_hover_text(t(es,"La estimación usa la tasa del perfil hasta disponer de una medida. El espacio real puede variar.", "The estimate uses the profile bitrate until measurements are available. Actual size may vary."));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn estimate_tracks_copy_fallback_and_encoder_warmup() {
        let mut r = Rates {
            source: Some(33_000_000),
            ..Default::default()
        };
        assert_eq!(r.output(Some("copy"), 12_000_000), (33_000_000, true));
        assert_eq!(r.output(Some("fallback"), 12_000_000), (12_000_000, false));
        r.encoded = Some(8_000_000);
        for method in ["fallback", "h264", "hevc"] {
            assert_eq!(r.output(Some(method), 12_000_000), (8_000_000, true));
        }
        assert_eq!(r.output(None, 12_000_000), (12_000_000, false));
    }
}
