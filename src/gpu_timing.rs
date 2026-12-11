//! GPU frame timings from the DirectX renderer (gpui-hrn).
//!
//! Disabled by default. When enabled, every presented frame is bracketed with D3D11 timestamp
//! queries and the results are collected a few frames later without stalling the GPU. Other
//! renderers never report samples.

use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

const MAX_SAMPLES: usize = 100_000;

static ENABLED: AtomicBool = AtomicBool::new(false);
static SAMPLES: Mutex<Vec<GpuFrameTiming>> = Mutex::new(Vec::new());

/// GPU time spent on one presented frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GpuFrameTiming {
    /// Whole scene, from clearing the target to the last draw before present.
    pub frame_ms: f32,
    /// Sum over all backdrop blur regions: copy, Kawase chain and composite.
    pub backdrop_blur_ms: f32,
    /// Number of backdrop blur regions in the frame.
    pub backdrop_blur_regions: u32,
}

/// Turns GPU timestamp collection on or off for all windows.
pub fn set_gpu_timing_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

/// Returns and clears the timings collected since the last call.
pub fn take_gpu_timings() -> Vec<GpuFrameTiming> {
    SAMPLES
        .lock()
        .map(|mut samples| std::mem::take(&mut *samples))
        .unwrap_or_default()
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn gpu_timing_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn push_gpu_timing(timing: GpuFrameTiming) {
    if let Ok(mut samples) = SAMPLES.lock()
        && samples.len() < MAX_SAMPLES
    {
        samples.push(timing);
    }
}
