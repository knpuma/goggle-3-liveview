// PC Display owns its own USB session and desktop controls. Do not mix
// TinkerGlass frames with the legacy EP v1 sender, or run both at once.
use super::{MINT, RED, egui, t};
use std::process::{Child, Command, Stdio};

#[derive(Default)]
pub(super) struct Companion {
    selected: bool,
    child: Option<Child>,
    failed: bool,
}

fn launch() -> std::io::Result<Child> {
    let path = std::env::current_exe()?.with_file_name("Eyepiece");
    let exe = path.join("pcdisplay.exe");
    for name in [
        "web/index.html",
        "avcodec-63.dll",
        "avdevice-63.dll",
        "avfilter-12.dll",
        "avformat-63.dll",
        "avutil-61.dll",
        "swresample-7.dll",
        "swscale-10.dll",
    ] {
        if !path.join(name).is_file() {
            return Err(std::io::ErrorKind::NotFound.into());
        }
    }
    crate::engine::quiet(&mut Command::new(exe))
        .current_dir(path)
        .arg("--desktop")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

impl Companion {
    pub fn controls(&mut self, ui: &mut egui::Ui, es: bool, busy: bool) -> bool {
        let l = |a, b| t(es, a, b);
        if let Some(child) = &mut self.child {
            match child.try_wait() {
                Ok(None) => ui
                    .ctx()
                    .request_repaint_after(std::time::Duration::from_secs(1)),
                result => {
                    self.failed = !matches!(result, Ok(Some(status)) if status.success());
                    self.child = None;
                }
            }
        }
        let running = self.child.is_some();
        ui.heading(l("Conexión de las gafas", "Goggles connection"));
        ui.add_enabled_ui(!busy && !running, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.selected, false, "SimView · ADB");
                ui.selectable_value(&mut self.selected, true, "PC Display");
            });
        });
        if !self.selected {
            ui.small(l(
                "Para Eyepiece v1 o una prueba local. Si usas TinkerGlass, elige PC Display.",
                "For Eyepiece v1 or a local test. For TinkerGlass, choose PC Display.",
            ));
            ui.separator();
            return false;
        }
        ui.add_space(8.);
        ui.heading("Eyepiece · PC Display 0.8.0");
        ui.label(l(
            "DJI Goggles 3 con TinkerGlass y PC Display. Solo para simulador. Nunca en vuelo.",
            "DJI Goggles 3 with TinkerGlass and PC Display. Simulator only. Never use in flight.",
        ));
        ui.separator();
        if !running {
            ui.label(l("Primer uso en las gafas", "First use on the goggles"));
            ui.small(l("En Chrome o Edge, comprueba la compatibilidad e importa Eyepiece/tinkerglass-mod.zip en la app de TinkerGlass. Instalar el receptor modifica las gafas.", "In Chrome or Edge, check compatibility and import Eyepiece/tinkerglass-mod.zip in the TinkerGlass app. Installing the receiver changes the goggles."));
            ui.hyperlink_to(
                l("Preparar receptor USB", "Prepare USB receiver"),
                "https://tinkerglass.org/app/",
            );
            ui.add_space(10.);
            ui.small(l("El panel local controla la pantalla y el envío. Puede reanudar la última transmisión. Cierra el panel con Quit antes de cambiar de conexión.", "The local panel controls screen sharing and may resume the previous stream. Use Quit before switching connections."));
            if ui
                .button(l("Abrir PC Display", "Open PC Display"))
                .clicked()
            {
                self.child = launch().ok();
                self.failed = self.child.is_none();
            }
            if self.failed {
                ui.colored_label(RED, l("No se pudo abrir PC Display. Extrae el ZIP completo y comprueba la compatibilidad con x64.", "Could not open PC Display. Extract the complete ZIP and check x64 support."));
            }
        } else {
            ui.colored_label(MINT, l("PC Display abierto", "PC Display open"));
            ui.label(l("Comprueba la señal y detén la emisión en el panel de PC Display. Usa Quit para volver a SimView.", "Check the picture and stop streaming in the PC Display panel. Use Quit to return to SimView."));
        }
        ui.separator();
        ui.small("PC Display © Zuim · AGPL-3.0-or-later");
        ui.hyperlink_to("toolya — https://toolya.dev", "https://toolya.dev");
        ui.hyperlink_to(
            l("Código y documentación", "Source and documentation"),
            "https://github.com/tinkerglass-org/tinkerglass-mod-pcdisplay/tree/v0.8.0",
        );
        true
    }
    pub fn selected(&self) -> bool {
        self.selected
    }
}
