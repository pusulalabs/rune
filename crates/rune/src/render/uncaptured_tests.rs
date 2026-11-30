use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

use super::{GpuError, GpuErrorKind, on_gpu_error};
use crate::render::Gpu;

fn source() -> wgpu::ErrorSource {
    Box::new(std::io::Error::other("probe"))
}

#[test]
fn kinds_follow_wuncaptured_and_webgpu_classes() {
    let memory = GpuError::of(&wgpu::Error::OutOfMemory { source: source() });
    let validation = GpuError::of(&wgpu::Error::Validation {
        source: source(),
        description: "bad buffer".into(),
    });
    let internal = GpuError::of(&wgpu::Error::Internal {
        source: source(),
        description: "driver".into(),
    });
    assert_eq!(
        [memory.kind(), validation.kind(), internal.kind()],
        [
            GpuErrorKind::OutOfMemory,
            GpuErrorKind::Validation,
            GpuErrorKind::Internal
        ],
    );
    assert!(
        validation.message().contains("bad buffer"),
        "{}",
        validation.message()
    );
    let web = [
        "GPUOutOfMemoryError",
        "GPUValidationError",
        "GPUInternalError",
        "GPUError",
    ]
    .map(|class| GpuError::web(class, "m").kind());
    assert_eq!(
        web,
        [
            GpuErrorKind::OutOfMemory,
            GpuErrorKind::Validation,
            GpuErrorKind::Internal,
            GpuErrorKind::Internal
        ]
    );
}

fn create_invalid_buffer(device: &wgpu::Device, label: &str) -> std::thread::Result<()> {
    catch_unwind(AssertUnwindSafe(|| {
        drop(device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: 4,
            usage: wgpu::BufferUsages::empty(),
            mapped_at_creation: false,
        }));
    }))
}

/// Runs in its own process (`uncaptured_errors_reach_rune_and_the_app`): the hook is process-wide
/// and the logging handler is off in other tests, which keep wgpu's panic.
#[test]
#[ignore]
fn uncaptured_errors_reach_rune_and_the_app_child() {
    crate::render::gpu_loss::enable_uncaptured_logging_for_test();
    static HEARD: Mutex<Vec<GpuError>> = Mutex::new(Vec::new());
    on_gpu_error(|error| HEARD.lock().unwrap().push(error.clone()));

    let display = Gpu::try_for_display(Gpu::wgpu_instance(), wgpu::Features::empty())
        .expect("display wgpu device");
    assert!(create_invalid_buffer(&display.device, "app-hook-logged").is_ok());
    let heard = HEARD.lock().unwrap().clone();
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert_eq!(heard[0].kind(), GpuErrorKind::Validation);
    assert!(
        heard[0].message().contains("app-hook-logged"),
        "{}",
        heard[0].message()
    );

    // A `GpuLossPolicy::Terminal` window still fails on it, as without a hook.
    let latch = crate::render::loss_latch::GpuLossLatch::new();
    display.attach_terminal_latch(Arc::clone(&latch));
    assert!(create_invalid_buffer(&display.device, "app-hook-terminal").is_ok());
    assert!(latch.is_failed(), "the Terminal latch must still trip");
    assert!(
        latch
            .reason()
            .unwrap_or_default()
            .contains("app-hook-terminal")
    );
    assert!(
        HEARD
            .lock()
            .unwrap()
            .last()
            .is_some_and(|e| e.message().contains("app-hook-terminal"))
    );

    // A hook that panics doesn't unwind into wgpu.
    on_gpu_error(|_| panic!("app hook"));
    assert!(create_invalid_buffer(&display.device, "app-hook-panics").is_ok());
}

#[test]
fn uncaptured_errors_reach_rune_and_the_app() {
    if !Gpu::test_adapter_available() {
        return;
    }
    let exe = std::env::current_exe().expect("test binary path");
    let output = std::process::Command::new(exe)
        .args([
            "--exact",
            "render::uncaptured::tests::uncaptured_errors_reach_rune_and_the_app_child",
            "--ignored",
            "--nocapture",
        ])
        .output()
        .expect("spawn child test");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "child failed: status={:?}\nstdout={}\nstderr={stderr}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
    );
    assert!(
        stderr.contains("rune: a GPU error went uncaptured"),
        "Rune still logs it:\n{stderr}"
    );
    assert!(
        stderr.contains("the app's GPU error hook panicked"),
        "{stderr}"
    );
}
