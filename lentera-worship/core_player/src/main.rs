use core_player::{app::{App, Command}, frame, host};
use winit::event_loop::{ControlFlow, EventLoop};

fn main() {
    let args: Vec<String> = std::env::args().collect();
        if args.get(1).map(|s| s.as_str()) == Some("--frame") {
        let (Some(path), Some(out)) = (args.get(2), args.get(3)) else {
            eprintln!("pemakaian: core_player --frame <klip> <keluaran.png> [premultiplied] [--at <detik|auto>]");
            std::process::exit(2);
        };
        let rest = &args[4.min(args.len())..];
        let pm = rest.iter().any(|a| a == "premultiplied");
        let at = rest
            .iter()
            .position(|a| a == "--at")
            .and_then(|i| rest.get(i + 1))
            .map(|s| s.as_str());
        match frame::run(path, out, pm, at) {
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
