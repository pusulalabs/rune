//! Guards for vendored winit's X11 XDND file drop receiver.

/// The receiver's own tests live beside it in vendored winit (`x11/dnd.rs`) and run only from
/// `vendor/winit`; this guard fails if a winit bump loses them or the code they test.
#[test]
fn vendored_winit_x11_file_drop_keeps_unresolved_paths_and_refuses_empty_drops() {
    let dnd_rs = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../vendor/winit/src/platform_impl/linux/x11/dnd.rs"
    ))
    .expect("read vendor/winit X11 dnd.rs");
    assert!(
        !dnd_rs.contains("canonicalize()?"),
        "dnd.rs must deliver a dropped path that does not resolve as given, not fail its whole list",
    );
    assert!(
        dnd_rs.contains(
            "fn a_path_that_does_not_resolve_is_delivered_as_given_beside_the_rest_of_its_list"
        ) && dnd_rs.contains("fn a_drop_is_finished_as_accepted_only_when_it_delivered_paths"),
        "dnd.rs must keep the tests of its URI list parsing and of the XdndFinished answer",
    );

    let processor_rs = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../vendor/winit/src/platform_impl/linux/x11/event_processor.rs"
    ))
    .expect("read vendor/winit X11 event_processor.rs");
    assert!(
        processor_rs.contains("Dnd::finish_state(self.dnd.result.as_ref())"),
        "XdndDrop must answer XdndFinished from what the drop delivered",
    );

    let patch = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../vendor/winit.patch"
    ))
    .expect("read vendor/winit.patch");
    assert!(
        patch.contains("src/platform_impl/linux/x11/dnd.rs") && patch.contains("fn finish_state"),
        "vendor/winit.patch must record the X11 file drop receiver's changes",
    );
}
