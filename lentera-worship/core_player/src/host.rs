use std::io::BufRead;
use std::thread;
use std::time::Duration;

use winit::event_loop::EventLoopProxy;

use crate::app::Command;
use crate::protocol::Cmd;

pub fn spawn_reader(proxy: EventLoopProxy<Command>) {
    thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            let Ok(line) = line else {
                break;
            };
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            match serde_json::from_str::<Cmd>(line) {
                Ok(cmd) => {
                    if proxy.send_event(Command::Proto(cmd)).is_err() {
                        trace("event loop tertutup");
                        return;
                    }
                }
                Err(e) => println!("error: JSON tidak valid: {e} | {line}"),
            }
        }
        trace("stdin eof");
        let _ = proxy.send_event(Command::Proto(Cmd::Quit));
        thread::sleep(Duration::from_secs(3));
        std::process::exit(1);
    });
}