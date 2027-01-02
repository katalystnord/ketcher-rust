#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// What the program was called until 0.3.1.
const OLD_NAME: &str = "ketcher-rust";
const NAME: &str = "ketch";

/// Take over the settings and templates from under the old name, once.
fn bring_settings() {
    let folders = eframe::storage_dir(OLD_NAME).zip(eframe::storage_dir(NAME));
    if let Some((old, new)) = folders
        && old.join("app.ron").is_file()
        && !new.join("app.ron").exists()
        && std::fs::create_dir_all(&new).is_ok()
    {
        // Without them it starts with settings as new.
        let _ = std::fs::copy(old.join("app.ron"), new.join("app.ron"));
    }
}

fn main() -> eframe::Result {
    bring_settings();
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"));
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Ketch")
        .with_app_id(NAME)
        .with_inner_size([1200.0, 800.0])
        .with_min_inner_size([860.0, 420.0]);
    if let Ok(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    let file = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    eframe::run_native(
        NAME,
        options,
        Box::new(move |cc| {
            let mut app = ketch::app::Ketch::new(&cc.egui_ctx, cc.storage);
            if let Some(file) = file {
                app.open_path(&file);
            }
            Ok(Box::new(app))
        }),
    )
}
