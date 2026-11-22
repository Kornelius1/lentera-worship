use serde::Serialize;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::ipc::{Channel, InvokeResponseBody};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpcBenchResult {
    sent: u64,
    failed: u64,
    seconds: f64,
    send_avg_ms: f64,
    send_max_ms: f64,
}

#[tauri::command]
pub async fn ipc_bench(
    frame_bytes: u32,
    fps: u32,
    seconds: u32,
    on_frame: Channel<InvokeResponseBody>,
) -> Result<IpcBenchResult, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<IpcBenchResult, String> {
        let size = (frame_bytes as usize).clamp(16, 64 * 1024 * 1024);
        let fps = fps.clamp(1, 120);
        let total = fps as u64 * seconds.clamp(1, 60) as u64;
        let tick = Duration::from_secs_f64(1.0 / fps as f64);
        let mut buf = vec![0x80u8; size];

        let start = Instant::now();
        let mut next = start;
        let mut sent = 0u64;
        let mut failed = 0u64;
        let mut sum = Duration::ZERO;
        let mut max = Duration::ZERO;

        for i in 0..total {
            let ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            buf[0..8].copy_from_slice(&i.to_le_bytes());
            buf[8..16].copy_from_slice(&ms.to_le_bytes());

            let t = Instant::now();
            let ok = on_frame
                .send(InvokeResponseBody::Raw(buf.clone()))
                .is_ok();
            let el = t.elapsed();

            if ok {
                sent += 1;
            } else {
                failed += 1;
            }
            sum += el;
            max = max.max(el);

            next += tick;
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else {
                next = now;
            }
        }

        let n = (sent + failed).max(1) as f64;
        Ok(IpcBenchResult {
            sent,
            failed,
            seconds: start.elapsed().as_secs_f64(),
            send_avg_ms: sum.as_secs_f64() * 1000.0 / n,
            send_max_ms: max.as_secs_f64() * 1000.0,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}