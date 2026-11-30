//! What an `AboutPanel` hands AppKit's standard About panel.
use super::{AboutOption, AboutPanel};

#[test]
fn an_empty_panel_hands_appkit_nothing_so_the_bundle_fills_every_line() {
    assert!(AboutPanel::new().options().is_empty());
}

#[test]
fn every_value_set_fills_its_own_option_and_only_those() {
    let icon = [0x89, b'P', b'N', b'G'];
    let panel = AboutPanel::new()
        .name("Atlas")
        .version("Sürüm 2.1")
        .build("")
        .copyright("© 2026 Atlas Survey")
        .credits("Surveyed with care.")
        .icon(icon);
    assert_eq!(
        panel.options(),
        [
            AboutOption::Name("Atlas"),
            AboutOption::Version("Sürüm 2.1"),
            AboutOption::Build(""),
            AboutOption::Copyright("© 2026 Atlas Survey"),
            AboutOption::Credits("Surveyed with care."),
            AboutOption::Icon(&icon),
        ]
    );
    assert_eq!(
        AboutPanel::new().copyright("© 2026").options(),
        [AboutOption::Copyright("© 2026")],
        "a value left unset keeps the bundle's"
    );
}

/// An empty build is handed over as one, which keeps AppKit from adding `CFBundleVersion` in
/// parentheses after the version line.
#[test]
fn an_empty_build_is_a_value_not_an_unset_one() {
    assert_eq!(
        AboutPanel::new().build("").options(),
        [AboutOption::Build("")]
    );
}

#[cfg(not(target_os = "macos"))]
#[test]
fn showing_it_without_appkit_is_an_error_not_a_silent_no_op() {
    assert_eq!(
        AboutPanel::new().name("Atlas").show(),
        Err("only macOS has a standard About panel".to_owned())
    );
}
