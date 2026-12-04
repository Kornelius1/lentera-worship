mod app;
mod decoder;
mod gpu;
mod stats;

use app::App;
use winit::event_loop::{ControlFlow, EventLoop};
use winit::platform::windows::EventLoopBuilderExtWindows;

pub fn run(path: String, eight_bit: bool) -> Result<(), String> {
    let info = decoder::probe(&path)?;
    println!(
        "klip: {} {}x{} @ {:.3} fps, pix_fmt={}, alpha={}",
        info.codec,
        info.width,
        info.height,
        info.fps,
        info.pix_fmt,
        info.has_alpha()
    );
    let allow_deep = !eight_bit && info.is_high_bit_depth();
    let event_loop = EventLoop::builder()
        .with_any_thread(true)
        .build()
        .map_err(|e| e.to_string())?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new(path, info, allow_deep);
    event_loop.run_app(&mut app).map_err(|e| e.to_string())
}
