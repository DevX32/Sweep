#![windows_subsystem = "windows"]

mod app;
mod components;
mod log;
mod models;
mod native;
mod registry;
mod scanner;
mod ui;

use cpui::{FontSpec, Options};
use models::SweepApp;

fn main() -> Result<(), cpui::Error> {
    let flat = |t: cpui::Theme| {
        let mut t = t.with_accent(cpui::Color::hex(0x8b7cf6));
        t.radius_sm = 3.0;
        t.radius = 3.0;
        t.radius_lg = 3.0;
        t
    };
    let mut options = Options::new("Sweep")
        .size(1400, 900)
        .integrated_title_bar(true)
        .themes(flat(cpui::Theme::light()), flat(cpui::Theme::dark()));
    options.fonts.ui.splice(
        0..0,
        [
            FontSpec::Bytes(include_bytes!("../assets/fonts/akrobat-regular.ttf")),
            FontSpec::Bytes(include_bytes!("../assets/fonts/akrobat-semibold.ttf")),
            FontSpec::Bytes(include_bytes!("../assets/fonts/akrobat-bold.ttf")),
        ],
    );
    options
        .fonts
        .mono
        .insert(0, FontSpec::Name("Cascadia Mono".into()));
    cpui::run(options, SweepApp::default())
}
