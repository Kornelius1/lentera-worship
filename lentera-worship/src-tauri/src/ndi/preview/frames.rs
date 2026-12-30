use std::sync::{Condvar, Mutex};

#[derive(Default)]
struct Slot {
    buf: Vec<u8>,
    w: usize,
    h: usize,
    fresh: bool,
    done: bool,
    dropped: u32,
}

#[derive(Default)]
pub(super) struct Frames {
    slot: Mutex<Slot>,
    cv: Condvar,
}

impl Frames {
    pub(super) fn push(&self, w: usize, h: usize, stride: usize, data: &[u8]) {
        let row = w * 4;
        if w == 0 || h == 0 || stride < row || data.len() < stride * (h - 1) + row {
            return;
        }
        let mut s = self.slot.lock().unwrap();
        if s.fresh {
            s.dropped += 1;
        }
        s.buf.clear();
        if stride == row {
            s.buf.extend_from_slice(&data[..row * h]);
        } else {
            for y in 0..h {
                s.buf.extend_from_slice(&data[y * stride..y * stride + row]);
            }
        }
        s.w = w;
        s.h = h;
        s.fresh = true;
        drop(s);
        self.cv.notify_one();
    }

    pub(super) fn finish(&self) {
        self.slot.lock().unwrap().done = true;
        self.cv.notify_all();
    }

    pub(super) fn take(&self, out: &mut Vec<u8>) -> Option<(usize, usize, u32)> {
        let mut s = self.slot.lock().unwrap();
        while !s.fresh && !s.done {
            s = self.cv.wait(s).unwrap();
        }
        if !s.fresh {
            return None;
        }
        std::mem::swap(out, &mut s.buf);
        s.fresh = false;
        let dropped = s.dropped;
        s.dropped = 0;
        Some((s.w, s.h, dropped))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_push_and_take_handles_stride_and_drops_stale() {
        let frames = Frames::default();
        let w = 2usize;
        let h = 2usize;
        let stride = 12usize;
        let mut frame1 = vec![0u8; stride * h];
        frame1[0..8].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        frame1[12..20].copy_from_slice(&[9, 10, 11, 12, 13, 14, 15, 16]);

        let mut frame2 = vec![0u8; stride * h];
        frame2[0..8].copy_from_slice(&[21, 22, 23, 24, 25, 26, 27, 28]);
        frame2[12..20].copy_from_slice(&[29, 30, 31, 32, 33, 34, 35, 36]);

        frames.push(w, h, stride, &frame1);
        frames.push(w, h, stride, &frame2);

        let mut out = Vec::new();
        let got = frames.take(&mut out).expect("harus ada frame");
        assert_eq!(got.0, w);
        assert_eq!(got.1, h);
        assert_eq!(got.2, 1);
        assert_eq!(
            out,
            vec![21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36]
        );
    }

    #[test]
    fn frames_finish_unblocks_take_with_none() {
        let frames = Frames::default();
        frames.finish();
        let mut out = Vec::new();
        assert!(frames.take(&mut out).is_none());
    }
}
