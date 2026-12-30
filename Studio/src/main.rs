#![cfg_attr(windows, windows_subsystem = "windows")]
mod benchmark;
mod cadence;
mod direct;
mod engine;
mod health;
mod input;
mod media;
mod prefs;
#[cfg(any(test, windows))]
mod preview_simd;
mod replay;
#[cfg(any(windows, all(target_os = "macos", target_arch = "aarch64")))]
mod sim;
#[allow(unused_attributes)]
#[path = "../../Native/tiles.rs"]
mod tiles;
mod timing;
mod ui;
mod update;
fn main() -> eframe::Result<()> {
    let icon = image::load_from_memory(include_bytes!("../../assets/FPVStudio.png"))
        .unwrap()
        .thumbnail(128, 128)
        .to_rgba8();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("FPV Studio")
            .with_inner_size([1230., 800.])
            .with_min_inner_size([960., 640.])
            .with_icon(eframe::egui::IconData {
                width: icon.width(),
                height: icon.height(),
                rgba: icon.into_raw(),
            }),
        ..Default::default()
    };
    eframe::run_native(
        "FPV Studio",
        options,
        Box::new(|cc| Ok(Box::new(ui::Studio::new(&cc.egui_ctx)))),
    )
}
