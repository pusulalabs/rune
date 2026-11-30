//! Device limits an app raises past Rune's own (`raise_gpu_limits`).

/// Asks every GPU device Rune makes from now on, process-wide, for `wanted`'s limits where they are
/// better than Rune's own, each capped at what the adapter has. Rune asks for wgpu's defaults
/// except the adapter's texture sizes, buffer alignments and buffer sizes, so a device has 256
/// texture array layers whatever the GPU has; an app whose compositor sizes texture arrays (or
/// anything else) from `Frame::device`'s limits raises those fields. Pass
/// `u64::MAX` or `u32::MAX` for as much as the adapter has, and build the rest from
/// `wgpu::Limits::downlevel_webgl2_defaults()`, which raises nothing.
///
/// Call it before [`crate::prewarm_gpu`], [`crate::warm_gpu`] and [`crate::App::run`]: a
/// prewarmed or parked device not yet taken is dropped (restarted on macOS) so the first window
/// gets the new limits, but a device already live keeps its own, and later windows and overlays
/// may share it. A device made again after a loss gets them. Rune's native Metal backend reports
/// fixed limits (1 GiB buffers), which cap what it gets, and a web canvas keeps Rune's own.
///
/// ```no_run
/// rune::raise_gpu_limits(wgpu::Limits {
///     max_buffer_size: u64::MAX,
///     max_storage_buffer_binding_size: u64::MAX,
///     max_texture_array_layers: u32::MAX,
///     ..wgpu::Limits::downlevel_webgl2_defaults()
/// });
/// ```
pub fn raise_gpu_limits(wanted: wgpu::Limits) {
    if crate::gpu::limits::raise(wanted) {
        super::device::invalidate_prewarm_for_policy();
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "device_limits_tests.rs"]
mod tests;
