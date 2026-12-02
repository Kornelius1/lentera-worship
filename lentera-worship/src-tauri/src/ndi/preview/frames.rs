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