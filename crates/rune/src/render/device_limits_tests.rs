use crate::render::Gpu;

/// What a CAD viewport asks for: as much as the adapter has of the three limits it sizes its
/// instance buffers and texture arrays from.
fn everything_of_three() -> wgpu::Limits {
    wgpu::Limits {
        max_buffer_size: u64::MAX,
        max_storage_buffer_binding_size: u64::MAX,
        max_texture_array_layers: u32::MAX,
        ..wgpu::Limits::downlevel_webgl2_defaults()
    }
}

/// Runs in its own process (`raised_limits_reach_a_new_device`): the limits are process-wide.
#[test]
#[ignore]
fn raised_limits_child() {
    super::raise_gpu_limits(everything_of_three());
    let Some(gpu) = Gpu::test_with_features(wgpu::Features::empty()) else {
        return;
    };
    let (device, adapter) = (gpu.device.limits(), gpu.adapter.limits());
    assert_eq!(device.max_buffer_size, adapter.max_buffer_size);
    assert_eq!(
        device.max_storage_buffer_binding_size,
        adapter.max_storage_buffer_binding_size
    );
    assert_eq!(
        device.max_texture_array_layers,
        adapter.max_texture_array_layers
    );
    assert_eq!(
        device.max_bind_groups,
        Gpu::required_device_limits(&adapter, 0).max_bind_groups,
        "the rest stay Rune's own"
    );
}

/// A device made after `raise_gpu_limits` has the adapter's limits where the app asked for all of
/// them, in a child process so no other test's device gets them.
#[test]
fn raised_limits_reach_a_new_device() {
    let exe = std::env::current_exe().expect("test binary path");
    let output = std::process::Command::new(exe)
        .args([
            "--exact",
            "render::device_limits::tests::raised_limits_child",
            "--ignored",
            "--nocapture",
        ])
        .output()
        .expect("spawn child test");
    assert!(
        output.status.success(),
        "child failed: status={:?}\nstdout={}\nstderr={}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}
