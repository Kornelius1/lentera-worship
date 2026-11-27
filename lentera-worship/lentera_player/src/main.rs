mod app;
mod decoder;
mod gpu;
mod stats;

use app::App;
use winit::event_loop::{ControlFlow, EventLoop};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = match args.get(1) {
        Some(p) => p.clone(),
        None => {
            eprintln!("pemakaian: alpha_spike <klip.mov> [--8bit]");
            std::process::exit(2);
        }
    };
    let info = match decoder::probe(&path) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    let force_8bit = args.iter().any(|a| a == "--8bit");
    let allow_deep = !force_8bit && info.is_high_bit_depth();
    println!(
        "klip: {} {}x{} @ {:.3} fps, pix_fmt={}, alpha={}",
        info.codec,
        info.width,
        info.height,
        info.fps,
        info.pix_fmt,
        info.has_alpha()
    );
    println!("tombol: A = ganti mode alpha, B = ganti latar, D = ganti jalur, Esc = keluar");
    let event_loop = EventLoop::new().expect("event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new(path, info, allow_deep);
    event_loop.run_app(&mut app).expect("jalankan aplikasi");
}