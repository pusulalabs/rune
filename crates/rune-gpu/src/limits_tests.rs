use super::raised;

/// An adapter with more than wgpu's defaults, as a desktop GPU has.
fn desktop() -> wgpu::Limits {
    wgpu::Limits {
        max_buffer_size: 1 << 40,
        max_storage_buffer_binding_size: 1 << 31,
        max_texture_array_layers: 2048,
        ..wgpu::Limits::default()
    }
}

/// What a CAD viewport asks for: all the adapter has of the three limits it sizes buffers and
/// texture arrays from, and nothing of the rest.
fn everything_of_three() -> wgpu::Limits {
    wgpu::Limits {
        max_buffer_size: u64::MAX,
        max_storage_buffer_binding_size: u64::MAX,
        max_texture_array_layers: u32::MAX,
        ..wgpu::Limits::downlevel_webgl2_defaults()
    }
}

#[test]
fn asking_for_everything_gets_the_adapters_limits_and_no_more() {
    let adapter = desktop();
    let limits = raised(
        wgpu::Limits::default(),
        Some(&everything_of_three()),
        &adapter,
    );
    assert_eq!(limits.max_buffer_size, adapter.max_buffer_size);
    assert_eq!(
        limits.max_storage_buffer_binding_size,
        adapter.max_storage_buffer_binding_size
    );
    assert_eq!(
        limits.max_texture_array_layers,
        adapter.max_texture_array_layers
    );
    assert!(
        limits.check_limits(&adapter),
        "never beyond what the adapter has"
    );
}

#[test]
fn what_the_app_leaves_low_stays_at_runes_own() {
    let base = wgpu::Limits {
        max_immediate_size: 128,
        ..wgpu::Limits::default()
    };
    let limits = raised(base.clone(), Some(&everything_of_three()), &desktop());
    let untouched = wgpu::Limits {
        max_buffer_size: base.max_buffer_size,
        max_storage_buffer_binding_size: base.max_storage_buffer_binding_size,
        max_texture_array_layers: base.max_texture_array_layers,
        ..limits
    };
    assert_eq!(untouched, base, "only the three fields asked for move");
}

#[test]
fn an_app_that_asks_nothing_gets_runes_own() {
    let base = wgpu::Limits::default();
    assert_eq!(raised(base.clone(), None, &desktop()), base);
}

#[test]
fn a_weaker_adapter_caps_what_is_asked() {
    let adapter = wgpu::Limits {
        max_buffer_size: 1 << 29,
        ..wgpu::Limits::default()
    };
    let limits = raised(
        wgpu::Limits::default(),
        Some(&everything_of_three()),
        &adapter,
    );
    assert_eq!(limits.max_buffer_size, 1 << 29);
    assert_eq!(
        limits.max_texture_array_layers,
        adapter.max_texture_array_layers
    );
}
