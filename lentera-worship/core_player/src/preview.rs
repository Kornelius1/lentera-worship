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
    let mut rgb = Vec::with_capacity((job.w * job.h * 3) as usize);
    for p in job.rgba.chunks_exact(4) {
        if job.bgr {
            rgb.extend_from_slice(&[p[2], p[1], p[0]]);
        } else {
            rgb.extend_from_slice(&p[..3]);
        }
    }
    rgb
}

fn write_jpeg(job: &Job, tmp: &str) -> Result<(), String> {
    let rgb = to_rgb(job);
    let file = std::fs::File::create(tmp).map_err(|e| e.to_string())?;
    let mut out = BufWriter::new(file);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80)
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
                        if std::fs::rename(&tmp, &job.path).is_ok() {
                            seq += 1;
                            println!("frame: {seq}");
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