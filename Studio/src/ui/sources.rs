use super::*;

pub(super) fn hint(es: bool, id: &str) -> &'static str {
    if id.starts_with("dji:") {
        t(
            es,
            "Conecta las DJI por USB y activa OTG y la vista compartida.",
            "Connect DJI via USB and enable OTG and LiveView sharing.",
        )
    } else if id.starts_with("uvc:") {
        t(
            es,
            "Capturadora UVC · HDMI de Walksnail o vídeo analógico AV",
            "UVC capture · Walksnail HDMI or analog AV video",
        )
    } else if id.starts_with("rtsp://") {
        t(
            es,
            "Walksnail · Conecta el equipo a la red de las Goggles X.",
            "Walksnail · Join the Goggles X network.",
        )
    } else {
        t(
            es,
            "Elige DJI por USB, capturadora UVC o Walksnail por RTSP.",
            "Choose DJI USB, UVC capture or Walksnail RTSP.",
        )
    }
}

impl Studio {
    // LiveView shares a running decoder only when there is exactly one
    // compatible input. Its source selection never writes a Multi assignment.
    pub(super) fn route_allowed(&mut self, next: Mode) -> bool {
        if next == Mode::Live {
            if let Some(i) = self.live_output {
                self.channel = i;
            } else {
                let mut busy = (0..4)
                    .filter(|&i| self.slots[i].input.is_some() || self.recordings[i].is_some());
                let first = busy.next();
                if busy.next().is_some() || self.recordings[4].is_some() {
                    self.note = t(self.prefs.es, "LiveView usa una sola señal. Deja una entrada activa en Multi y termina de grabar el mosaico.", "LiveView uses one feed. Leave only one input active in Multi and finish the grid recording.").into();
                    return false;
                }
                if let Some(i) = first {
                    self.channel = i;
                    self.live_id.clone_from(&self.prefs.grid.ids[i]);
                } else {
                    self.channel = 0;
                }
            }
        }
        if next == Mode::Multi
            && let Some(i) = self.live_output
            && self.busy()
            && self.live_id != self.prefs.grid.ids[i]
        {
            self.note = t(self.prefs.es, "Desconecta la entrada de LiveView y termina de guardar para conservar las asignaciones de Multi.", "Disconnect the LiveView input and finish saving to keep your Multi assignments.").into();
            return false;
        }
        true
    }

    pub(super) fn source_id(&self, i: usize) -> &str {
        if self.mode == Mode::Live {
            &self.live_id
        } else {
            &self.prefs.grid.ids[i]
        }
    }

    pub(super) fn input_taken(&self, i: usize, id: &str) -> bool {
        self.mode == Mode::Multi
            && self
                .prefs
                .grid
                .ids
                .iter()
                .enumerate()
                .any(|(j, k)| j != i && k == id)
    }

    pub(super) fn suggest_live_source(&mut self) {
        // A USB rescan does not discover RTSP endpoints. Never replace a
        // previous selection with a different camera if one is disconnected.
        if self.mode == Mode::Live
            && self.live_id.is_empty()
            && self.slots[self.channel].input.is_none()
            && let Some((id, _)) = self.devices.iter().find(|(k, _)| k.starts_with("dji:"))
        {
            self.live_id.clone_from(id);
        }
    }

    pub(super) fn edit_rtsp(&mut self, i: usize) {
        self.channel = i;
        self.wifi.count = 1;
        let id = self.source_id(i);
        if let Some(raw) = id.strip_prefix("rtsp://")
            && input::valid_endpoint(id)
        {
            let (addr, adapter) = raw.split_once('#').unwrap_or((raw, ""));
            let (host, path) = addr.split_once('/').unwrap_or((addr, ""));
            let (ip, port) = host.split_once(':').unwrap_or((host, "554"));
            self.wifi = Wifi {
                host: ip.into(),
                port: port.parse().unwrap_or(554),
                path: format!("/{path}"),
                adapter: adapter.into(),
                count: 1,
            };
        }
        self.pane = Pane::Wifi;
    }

    pub(super) fn choose_source(&mut self, i: usize, id: String) {
        if self.mode == Mode::Live {
            self.live_id = id;
        } else {
            self.prefs.grid.ids[i] = id;
        }
    }

    pub(super) fn source_picker(&mut self, ui: &mut Ui, i: usize, w: f32, running: bool) {
        let es = self.prefs.es;
        let multi = self.mode == Mode::Multi;
        let mut id = self.source_id(i).to_owned();
        let unset = if multi {
            t(es, "Sin asignar", "Unassigned")
        } else {
            t(es, "Elegir entrada", "Choose input")
        };
        let label = if id.is_empty() {
            unset.into()
        } else if let Some((_, label)) = self.devices.iter().find(|(k, _)| k == &id) {
            label.clone()
        } else if let Some(url) = id.strip_prefix("rtsp://") {
            format!("Walksnail · {}", url.split('/').next().unwrap_or_default())
        } else if multi {
            id.clone()
        } else {
            t(
                es,
                "No disponible · Buscar entradas",
                "Unavailable · Scan inputs",
            )
            .into()
        };
        let mut edit = false;
        ui.add_enabled_ui(!running, |ui| {
            ui.set_max_width(w);
            ComboBox::from_id_salt("input")
                .width(w)
                .truncate()
                .selected_text(label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut id, String::new(), unset);
                    if !multi {
                        ui.separator();
                        ui.strong(t(es, "DJI por USB", "DJI via USB"));
                    }
                    for (key, label) in self.devices.iter().filter(|(k, _)| k.starts_with("dji:")) {
                        ui.add_enabled_ui(!self.input_taken(i, key), |ui| {
                            ui.selectable_value(&mut id, key.clone(), label);
                        });
                    }
                    if !multi {
                        if !self.devices.iter().any(|(k, _)| k.starts_with("dji:")) {
                            ui.small(t(
                                es,
                                "Activa OTG y la vista compartida.",
                                "Enable OTG and LiveView sharing.",
                            ));
                        }
                        ui.separator();
                        ui.strong(t(
                            es,
                            "Capturadoras y cámaras UVC",
                            "UVC capture devices and cameras",
                        ));
                        ui.small(t(
                            es,
                            "Walksnail por HDMI o receptor analógico por AV.",
                            "Walksnail via HDMI or analog receiver via AV.",
                        ));
                    }
                    for (key, label) in self.devices.iter().filter(|(k, _)| !k.starts_with("dji:"))
                    {
                        ui.add_enabled_ui(!self.input_taken(i, key), |ui| {
                            ui.selectable_value(&mut id, key.clone(), label);
                        });
                    }
                    if !multi {
                        ui.small(t(
                            es,
                            "Si falta un dispositivo, pulsa Buscar entradas.",
                            "If a device is missing, use Scan inputs.",
                        ));
                        ui.separator();
                    }
                    if ui.button("Walksnail · RTSP").clicked() {
                        edit = true;
                        ui.close_menu();
                    }
                });
        });
        if id != self.source_id(i) {
            self.choose_source(i, id);
        }
        if edit {
            self.edit_rtsp(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Studio {
        let mut s = Studio::new(&Context::default());
        s.prefs = Prefs::default();
        s.prefs.grid.ids = [
            "dji:1",
            "uvc:analog",
            "rtsp://192.168.10.1:8554/stream#en1",
            "uvc:hdmi",
        ]
        .map(String::from);
        s.devices = vec![
            ("dji:1".into(), "DJI Goggles 3".into()),
            ("uvc:analog".into(), "UVC AV".into()),
            ("uvc:hdmi".into(), "UVC HDMI".into()),
        ];
        s.mode = Mode::Live;
        s
    }

    #[test]
    fn live_choices_survive_rescan_without_changing_multi() {
        let mut s = setup();
        let assigned = s.prefs.grid.ids.clone();
        s.suggest_live_source();
        assert_eq!(s.source_id(0), "dji:1");
        for id in &assigned {
            assert!(!s.input_taken(0, id));
            s.choose_source(0, id.clone());
            s.suggest_live_source();
            assert_eq!(s.source_id(0), id);
            assert_eq!(s.output(), Some(0));
            assert_eq!(s.prefs.grid.ids, assigned);
        }
        s.devices.clear();
        s.suggest_live_source();
        assert_eq!(s.source_id(0), "uvc:hdmi");
        s.go(Mode::Home);
        assert!(s.route_allowed(Mode::Multi));
        s.mode = Mode::Multi;
        assert!(s.input_taken(0, "uvc:hdmi"));
        assert!(!s.input_taken(3, "uvc:hdmi"));
        assert_eq!(s.prefs.grid.ids, assigned);
    }

    #[test]
    fn live_walksnail_is_one_private_endpoint() {
        let mut s = setup();
        s.wifi.count = 4;
        s.choose_source(0, s.prefs.grid.ids[2].clone());
        s.edit_rtsp(0);
        assert_eq!(s.wifi.count, 1);
        assert_eq!(s.wifi.host, "192.168.10.1");
        assert_eq!(s.wifi.port, 8554);
        assert_eq!(s.wifi.path, "/stream");
        assert_eq!(s.wifi.adapter, "en1");
        assert!(s.pane == Pane::Wifi);
    }

    #[test]
    fn menu_protects_active_inputs_and_recordings() {
        let mut s = setup();
        s.mode = Mode::Home;
        s.slots[2].input = Some(Work::start(|_| Ok(())));
        s.recordings[4] = Some(Work::start(|_| Ok(())));
        assert!(!s.route_allowed(Mode::Live));
        s.recordings[4] = None;
        assert!(s.route_allowed(Mode::Live));
        assert_eq!(s.channel, 2);
        assert_eq!(s.live_id, s.prefs.grid.ids[2]);
        s.live_output = Some(2);
        assert!(s.route_allowed(Mode::Multi));
        s.live_id = "uvc:other".into();
        assert!(!s.route_allowed(Mode::Multi));
        assert!(s.slots[2].input.is_some());
        s.slots[2].input = None;
        assert!(s.route_allowed(Mode::Multi));
    }
}
