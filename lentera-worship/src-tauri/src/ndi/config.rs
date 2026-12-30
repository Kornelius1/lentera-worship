use std::sync::atomic::{AtomicBool, AtomicU32};

pub(crate) const HARD_MAX_FPS: u32 = 60;

pub(crate) static MAX_FPS: AtomicU32 = AtomicU32::new(0);

pub(crate) static STATS_ON: AtomicBool = AtomicBool::new(false);