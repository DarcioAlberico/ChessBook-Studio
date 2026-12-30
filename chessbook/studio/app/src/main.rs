#![windows_subsystem = "windows"]

use std::path::PathBuf;

use chessbook_studio::{NAME, Studio, user_folder};
use eframe::egui::{IconData, Vec2, ViewportBuilder, vec2};
#[cfg(windows)]
use eframe::{egui_wgpu::WgpuSetup, wgpu::Backends};

const SIZE: Vec2 = vec2(1280.0, 800.0);
const MIN_SIZE: Vec2 = vec2(640.0, 400.0);

/// Undoes the size and the place a window had when it was closed minimized,
/// which are stored as if they were its own.
fn mend(window: ViewportBuilder) -> ViewportBuilder {
    if window.inner_size.is_none_or(|size| size.x >= MIN_SIZE.x && size.y >= MIN_SIZE.y) {
        return window;
    }
    ViewportBuilder { position: None, ..window }.with_inner_size(SIZE)
}

fn icon() -> IconData {
    let picture =
        include_bytes!("../../../../src/Resource_Files/icon/app_icons_alt/app_icon_256.png");
    eframe::icon_data::from_png_bytes(picture).unwrap_or_default()
}

fn main() -> eframe::Result {
    let mut options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(NAME)
            .with_inner_size(SIZE)
            .with_min_inner_size(MIN_SIZE)
            .with_icon(icon()),
        window_builder: Some(Box::new(mend)),
        ..Default::default()
    };
    // Every Windows has it, and starting the others too takes a third of the
    // time the window needs to open. `WGPU_BACKEND` still chooses another.
    #[cfg(windows)]
    if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.instance_descriptor.backends = Backends::from_env().unwrap_or(Backends::DX12);
    }
    chessbook_studio::for_the_page(&mut options);
    run(options)
}

fn studio(creation: &eframe::CreationContext) -> Studio {
    let mut studio = Studio::default();
    if let Some(storage) = creation.storage {
        studio.restore(storage, &user_folder());
    }
    if let Some(path) = std::env::args_os().nth(1) {
        studio.start(&PathBuf::from(path));
    }
    studio
}

#[cfg(not(target_os = "macos"))]
fn run(options: eframe::NativeOptions) -> eframe::Result {
    eframe::run_native(NAME, options, Box::new(|creation| Ok(Box::new(studio(creation)))))
}

/// The loop is made here for the system to be listened to before it runs, which
/// is when the file that opened the program is told.
#[cfg(target_os = "macos")]
fn run(options: eframe::NativeOptions) -> eframe::Result {
    use winit::platform::macos::EventLoopBuilderExtMacOS;
    // The menu of the library quits without asking about the changes.
    let events =
        winit::event_loop::EventLoop::with_user_event().with_default_menu(false).build()?;
    chessbook_studio::mac::listen();
    let app = Box::new(|creation: &eframe::CreationContext| {
        Ok(Box::new(studio(creation)) as Box<dyn eframe::App>)
    });
    let mut program = eframe::create_native(NAME, options, app, &events);
    events.run_app(&mut program)?;
    Ok(())
}
