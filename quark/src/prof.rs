//! Compteurs de profilage facultatifs (`QUARK_PROFILE=1`), sans dépendance.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

pub const NAMES: &[&str] = &[
    "clear",
    "fill_rect",
    "fill_round",
    "stroke_round",
    "gradient",
    "fill_path",
    "stroke_path",
    "line",
    "mask",
    "draw_layer",
    "draw_layer_rounded",
    "draw_image",
    "glyph",
    "text_line",
];

pub const CLEAR: usize = 0;
pub const FILL_RECT: usize = 1;
pub const FILL_ROUND: usize = 2;
#[allow(dead_code)]
pub const STROKE_ROUND: usize = 3;
pub const GRADIENT: usize = 4;
pub const FILL_PATH: usize = 5;
pub const STROKE_PATH: usize = 6;
#[allow(dead_code)]
pub const LINE: usize = 7;
pub const MASK: usize = 8;
pub const DRAW_LAYER: usize = 9;
pub const DRAW_LAYER_ROUNDED: usize = 10;
pub const DRAW_IMAGE: usize = 11;
pub const GLYPH: usize = 12;
pub const TEXT_LINE: usize = 13;

const COUNTERS: usize = 14;
static NANOS: [AtomicU64; COUNTERS] = [const { AtomicU64::new(0) }; COUNTERS];
static CALLS: [AtomicU64; COUNTERS] = [const { AtomicU64::new(0) }; COUNTERS];
static ENABLED: AtomicBool = AtomicBool::new(false);
static INIT: std::sync::Once = std::sync::Once::new();

static INITIALIZED: AtomicBool = AtomicBool::new(false);

pub fn enabled() -> bool {
    if !INITIALIZED.load(Ordering::Relaxed) {
        INIT.call_once(|| {
            ENABLED.store(
                std::env::var_os("QUARK_PROFILE").is_some(),
                Ordering::Relaxed,
            );
            INITIALIZED.store(true, Ordering::Relaxed);
        });
    }
    ENABLED.load(Ordering::Relaxed)
}

pub struct Guard {
    slot: usize,
    start: Option<Instant>,
}

impl Guard {
    pub fn new(slot: usize) -> Self {
        Self {
            slot,
            start: if enabled() {
                Some(Instant::now())
            } else {
                None
            },
        }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(start) = self.start {
            NANOS[self.slot].fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);
            CALLS[self.slot].fetch_add(1, Ordering::Relaxed);
        }
    }
}

pub fn reset() {
    for index in 0..COUNTERS {
        NANOS[index].store(0, Ordering::Relaxed);
        CALLS[index].store(0, Ordering::Relaxed);
    }
}

pub fn report() -> String {
    let mut parts = Vec::new();
    for (index, name) in NAMES.iter().enumerate() {
        let ns = NANOS[index].load(Ordering::Relaxed);
        let calls = CALLS[index].load(Ordering::Relaxed);
        if calls > 0 {
            parts.push(format!("{name}={:.2}ms/{calls}", ns as f64 / 1_000_000.0));
        }
    }
    parts.join(" ")
}
