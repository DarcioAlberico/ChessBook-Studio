#![windows_subsystem = "windows"]

use std::path::PathBuf;

use chessbook_studio::{NAME, Studio};
use eframe::egui::ViewportBuilder;
#[cfg(windows)]
use eframe::{egui_wgpu::WgpuSetup, wgpu::Backends};

fn main() -> eframe::Result {
    #[cfg_attr(not(windows), expect(unused_mut))]
    let mut options = eframe::NativeOptions {
        viewport: ViewportBuilder::default().with_title(NAME).with_inner_size([1280.0, 800.0]),
        ..Default::default()
    };
    // Every Windows has it, and starting the others too takes a third of the
    // time the window needs to open. `WGPU_BACKEND` still chooses another.
    #[cfg(windows)]
    if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.instance_descriptor.backends = Backends::from_env().unwrap_or(Backends::DX12);
    }
    eframe::run_native(
        NAME,
        options,
        Box::new(|_| {
            let mut studio = Studio::default();
            if let Some(book) = std::env::args_os().nth(1) {
                studio.open(&PathBuf::from(book));
            }
            Ok(Box::new(studio))
        }),
    )
}
