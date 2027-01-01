#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"));
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Ketcher")
        .with_app_id("ketcher-rust")
        .with_inner_size([1200.0, 800.0])
        .with_min_inner_size([860.0, 420.0]);
    if let Ok(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    // What is dragged stays at the pointer instead of some frames behind it.
    options.wgpu_options.surface = eframe::egui_wgpu::SurfaceConfig::LOW_LATENCY;
    let file = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    eframe::run_native(
        "ketcher-rust",
        options,
        Box::new(move |cc| {
            let mut app = ketcher::app::Ketcher::new(&cc.egui_ctx, cc.storage);
            if let Some(file) = file {
                app.open_path(&file);
            }
            Ok(Box::new(app))
        }),
    )
}
