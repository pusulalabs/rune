//! Device limits an app asks for beyond Rune's own (`rune::raise_gpu_limits`), process-wide.
//!
//! Rune asks a device for wgpu's default limits (`Limits::downlevel_defaults` on a weaker
//! adapter) with the adapter's texture sizes, buffer alignments and buffer sizes, which leaves
//! the rest at wgpu's defaults: 256 texture array layers, for one. An app that sizes its own
//! texture arrays or other resources from the device's limits (a raster tile array) raises the
//! fields it reads, here, to as much as the adapter has.

use std::sync::Mutex;

/// What the app asked for, once it did.
static WANTED: Mutex<Option<wgpu::Limits>> = Mutex::new(None);

/// Asks devices made from now on for `wanted`'s limits where they are better than Rune's own,
/// each capped at the adapter's. Returns whether this changes what was asked before.
pub fn raise(wanted: wgpu::Limits) -> bool {
    let mut slot = WANTED.lock().unwrap_or_else(|e| e.into_inner());
    let changed = slot.as_ref() != Some(&wanted);
    *slot = Some(wanted);
    changed
}

/// The limits a device on an adapter with `adapter`'s asks for: Rune's own `base`, raised to
/// what the app asked for (`raise`).
pub fn required(base: wgpu::Limits, adapter: &wgpu::Limits) -> wgpu::Limits {
    raised(
        base,
        WANTED.lock().unwrap_or_else(|e| e.into_inner()).as_ref(),
        adapter,
    )
}

/// `base`, field by field the better of it and `wanted` capped at `adapter`: never beyond what the
/// adapter has, and never below `base`.
fn raised(
    base: wgpu::Limits,
    wanted: Option<&wgpu::Limits>,
    adapter: &wgpu::Limits,
) -> wgpu::Limits {
    match wanted {
        Some(wanted) => base.or_better_values_from(&wanted.clone().or_worse_values_from(adapter)),
        None => base,
    }
}

#[cfg(test)]
#[path = "limits_tests.rs"]
mod tests;
