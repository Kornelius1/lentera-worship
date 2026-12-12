use std::io::BufWriter;
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};

pub struct Job {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    pub bgr: bool,
    pub path: String,
}

pub struct Encoder {
    tx: SyncSender<Job>,
}

fn to_rgb(job: &Job) -> Vec<u8> {
    let n = (job.w * job.h) as usize;
    let mut rgb = vec![0u8; n * 3];
    for (d, p) in rgb.chunks_exact_mut(3).zip(job.rgba.chunks_exact(4)) {
        if job.bgr {
            d[0] = p[2];
            d[1] = p[1];
            d[2] = p[0];
        } else {
            d[0] = p[0];
            d[1] = p[1];
            d[2] = p[2];
        }
    }
    rgb
}

fn write_jpeg(job: &Job, tmp: &str) -> Result<(), String> {
    let rgb = to_rgb(job);
    if let Some(parent) = std::path::Path::new(tmp).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let file = std::fs::File::create(tmp).map_err(|e| e.to_string())?;
    let mut out = BufWriter::new(file);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 60)
        .encode(&rgb, job.w, job.h, image::ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())
}

impl Encoder {
    pub fn new() -> Self {
        let (tx, rx) = sync_channel::<Job>(1);
        std::thread::spawn(move || {
            let mut seq: u64 = 0;
            for job in rx {
                let tmp = format!("{}.tmp", job.path);
                match write_jpeg(&job, &tmp) {
                    Ok(()) => {
                        let mut ok = std::fs::rename(&tmp, &job.path).is_ok();
                        if !ok {
                            let _ = std::fs::remove_file(&job.path);
                            ok = std::fs::rename(&tmp, &job.path).is_ok();
                        }
                        if ok {
                            seq += 1;
                            println!("frame: {seq}");
                        } else {
                            println!("error: rename preview gagal");
                        }
                    }   
                    Err(e) => println!("error: {e}"),
                }
            }
        });
        Self { tx }
    }

    pub fn submit(&self, job: Job) -> bool {
        !matches!(
            self.tx.try_send(job),
            Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_))
        )
    }
}