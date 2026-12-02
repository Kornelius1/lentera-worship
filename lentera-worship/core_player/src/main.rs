mod app;
mod assets;
mod frame;
mod host;
mod message;
mod preview;
mod protocol;
mod renderer;
mod scene;
mod text;
mod ndi;

use app::{App, Command};
use winit::event_loop::{ControlFlow, EventLoop};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("--frame") {
        let (Some(path), Some(out)) = (args.get(2), args.get(3)) else {
            eprintln!("pemakaian: core_player --frame <klip> <keluaran.png> [premultiplied]");
            std::process::exit(2);
        };
        let pm = args.get(4).map(|s| s.as_str()) == Some("premultiplied");
        match frame::run(path, out, pm) {
            Ok(()) => std::process::exit(0),
            Err(e) => {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
        }
    }
    let event_loop = EventLoop::<Command>::with_user_event()
        .build()
        .expect("event loop");
    event_loop.set_control_flow(ControlFlow::Wait);
    host::spawn_reader(event_loop.create_proxy());
    println!("info: siap menerima perintah");
    let proxy = event_loop.create_proxy();
    let mut app = App::new(proxy);
    event_loop.run_app(&mut app).expect("jalankan aplikasi");
}
