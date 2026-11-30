//! `on_gpu_error`: every uncaptured GPU error Rune's own handler hears, for an app that tells
//! its user (a full GPU) rather than only logging. wgpu keeps one uncaptured-error handler per
//! device and Rune's drives its logging and `GpuLossPolicy`, so an app that set its own would
//! turn those off; this hook hears the same errors without replacing anything.

use std::sync::{Arc, RwLock};

/// What went wrong, as wgpu and WebGPU sort uncaptured errors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GpuErrorKind {
    /// The GPU or driver refused an allocation. What was being made is invalid, and whatever
    /// uses it later fails validation.
    OutOfMemory,
    /// A call broke wgpu's or WebGPU's rules.
    Validation,
    /// The implementation failed in a way that is neither: a shader the driver couldn't compile,
    /// say.
    Internal,
}

/// An uncaptured GPU error, as [`on_gpu_error`]'s hook hears it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuError {
    kind: GpuErrorKind,
    message: String,
}

impl GpuError {
    pub(crate) fn new(kind: GpuErrorKind, message: impl Into<String>) -> GpuError {
        GpuError {
            kind,
            message: message.into(),
        }
    }

    pub(crate) fn of(error: &wgpu::Error) -> GpuError {
        let kind = match error {
            wgpu::Error::OutOfMemory { .. } => GpuErrorKind::OutOfMemory,
            wgpu::Error::Validation { .. } => GpuErrorKind::Validation,
            wgpu::Error::Internal { .. } => GpuErrorKind::Internal,
        };
        GpuError::new(kind, error.to_string())
    }

    /// An error a browser's WebGPU device reported, by the name of its class.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) fn web(class: &str, message: impl Into<String>) -> GpuError {
        let kind = match class {
            "GPUOutOfMemoryError" => GpuErrorKind::OutOfMemory,
            "GPUValidationError" => GpuErrorKind::Validation,
            // `GPUInternalError`, and the base `GPUError` a browser may fire for anything else.
            _ => GpuErrorKind::Internal,
        };
        GpuError::new(kind, message)
    }

    /// What kind of error it is.
    pub fn kind(&self) -> GpuErrorKind {
        self.kind
    }

    /// wgpu's description of it (the browser's on WebGPU).
    pub fn message(&self) -> &str {
        &self.message
    }
}

type Hook = Arc<dyn Fn(&GpuError) + Send + Sync>;

static HOOK: RwLock<Option<Hook>> = RwLock::new(None);

/// Calls `f` with every uncaptured error on a GPU device Rune draws windows and overlays with,
/// after Rune's own handling of it: its log line, and a [`crate::GpuLossPolicy::Terminal`]
/// window's failure. What Rune does with the error is the same with or without a hook.
///
/// `f` runs on whatever thread wgpu reports the error on, often inside a submission, with wgpu's
/// locks held: it must not call into wgpu, and it should be quick. To act on the UI thread,
/// queue what it hears where the app's `poll` reads it and call the app's
/// [`Waker`](crate::Waker), as a worker thread does. A panic in `f` is caught and logged.
///
/// A later call replaces the hook. Errors that an error scope captured, those on headless
/// devices (`Gpu::headless`, offscreen renders) and those on Rune's native Metal backend, which
/// reports a failed command buffer as a lost device instead, never reach it.
///
/// ```no_run
/// use rune::{GpuErrorKind, on_gpu_error};
///
/// on_gpu_error(|error| {
///     if error.kind() == GpuErrorKind::OutOfMemory {
///         eprintln!("the GPU is full: {}", error.message());
///     }
/// });
/// ```
pub fn on_gpu_error(f: impl Fn(&GpuError) + Send + Sync + 'static) {
    *HOOK.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(f));
}

/// Tells the app's hook about `error`. A panic in the hook would unwind into wgpu, which calls
/// the handler inside its own work, so it is caught here.
pub(crate) fn report(error: &GpuError) {
    let hook = HOOK.read().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(hook) = hook else { return };
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| hook(error))).is_err() {
        eprintln!(
            "rune: the app's GPU error hook panicked on: {}",
            error.message()
        );
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "uncaptured_tests.rs"]
mod tests;
