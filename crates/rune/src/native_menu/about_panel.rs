//! What AppKit's standard About panel shows, for an app that fills in its own name, version,
//! copyright, credits and icon (`orderFrontStandardAboutPanelWithOptions:`).

/// The values the standard About panel shows in place of the bundle's: AppKit's panel on
/// macOS, with the application name, version line, copyright, credits text and icon. Every
/// value left unset keeps AppKit's own, read from the bundle's `Info.plist`.
///
/// [`AboutPanel::show`] puts it up; an app shows it from its About item, so the menu keeps
/// AppKit's look and the values follow the app's language:
///
/// ```no_run
/// use rune::{AboutPanel, App, AppSpec, MenuItem, el};
///
/// const ICON: &[u8] = &[]; // the app's PNG, as `include_bytes!` reads it
///
/// App::new(AppSpec::new("Atlas", (640.0, 480.0), || (), |_, _| el()))
///     .menu_item(MenuItem::about("About Atlas", |_: &mut (), _| {
///         let panel = AboutPanel::new()
///             .name("Atlas")
///             .version("Version 2.1")
///             .build("")
///             .copyright("© 2026 Atlas Survey")
///             .icon(ICON);
///         if let Err(error) = panel.show() {
///             eprintln!("no About panel: {error}");
///         }
///     }))
///     .run();
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AboutPanel {
    name: Option<String>,
    version: Option<String>,
    build: Option<String>,
    copyright: Option<String>,
    credits: Option<String>,
    icon: Option<Vec<u8>>,
}

/// One value the panel is handed, by the AppKit option it fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AboutOption<'a> {
    /// `NSAboutPanelOptionApplicationName`.
    Name(&'a str),
    /// `NSAboutPanelOptionApplicationVersion`.
    Version(&'a str),
    /// `NSAboutPanelOptionVersion`.
    Build(&'a str),
    /// The `Copyright` key AppKit documents for `orderFrontStandardAboutPanelWithOptions:`.
    Copyright(&'a str),
    /// `NSAboutPanelOptionCredits`, as plain attributed text.
    Credits(&'a str),
    /// `NSAboutPanelOptionApplicationIcon`: image bytes `NSImage` reads.
    Icon(&'a [u8]),
}

impl AboutPanel {
    /// A panel that shows what the bundle says until a value is set.
    pub fn new() -> Self {
        Self::default()
    }

    /// The application name, the panel's title line. Unset, AppKit shows `CFBundleName`.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// The version line under the name. AppKit shows a value that starts with a word as it is
    /// ("Sürüm 2.1") and puts "Version" before one that looks like a number ("2.1"), so a
    /// localized line needs no AppKit localization. Unset, AppKit shows
    /// `CFBundleShortVersionString`.
    pub fn version(mut self, version: impl Into<String>) -> Self {
        self.version = Some(version.into());
        self
    }

    /// The build number AppKit shows in parentheses after the version. An empty string shows
    /// none; unset, AppKit shows `CFBundleVersion`.
    pub fn build(mut self, build: impl Into<String>) -> Self {
        self.build = Some(build.into());
        self
    }

    /// The copyright line at the bottom. Unset, AppKit shows `NSHumanReadableCopyright`.
    pub fn copyright(mut self, copyright: impl Into<String>) -> Self {
        self.copyright = Some(copyright.into());
        self
    }

    /// Plain text in the scrolling area between the version and the copyright, in the panel's
    /// own font and colour. Unset, AppKit shows the bundle's `Credits.rtf` (or `.rtfd`,
    /// `.html`), or nothing.
    pub fn credits(mut self, credits: impl Into<String>) -> Self {
        self.credits = Some(credits.into());
        self
    }

    /// The icon at the top: PNG, TIFF, `.icns` or anything else `NSImage` reads. Unset, AppKit
    /// shows the application icon (`set_app_icon`'s while one is set, else the bundle's).
    /// [`AboutPanel::show`] fails on bytes that aren't an image rather than showing the panel
    /// without it.
    pub fn icon(mut self, image: impl Into<Vec<u8>>) -> Self {
        self.icon = Some(image.into());
        self
    }

    /// The values set, in the order AppKit's options take them.
    pub(crate) fn options(&self) -> Vec<AboutOption<'_>> {
        let text = [
            self.name.as_deref().map(AboutOption::Name),
            self.version.as_deref().map(AboutOption::Version),
            self.build.as_deref().map(AboutOption::Build),
            self.copyright.as_deref().map(AboutOption::Copyright),
            self.credits.as_deref().map(AboutOption::Credits),
        ];
        text.into_iter()
            .flatten()
            .chain(self.icon.as_deref().map(AboutOption::Icon))
            .collect()
    }

    /// Puts up AppKit's standard About panel with these values, or brings it to the front with
    /// them if it is open. Call it on the main thread, as a menu item's action runs.
    ///
    /// - **macOS:** `orderFrontStandardAboutPanelWithOptions:`. Errors off the main thread
    ///   and when [`AboutPanel::icon`] isn't an image.
    /// - **Everywhere else:** an error; there is no standard About panel to show, and nothing
    ///   is shown.
    pub fn show(&self) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        {
            mac::show(&self.options())
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err("only macOS has a standard About panel".to_owned())
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::AboutOption;
    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{
        NSAboutPanelOptionApplicationIcon, NSAboutPanelOptionApplicationName,
        NSAboutPanelOptionApplicationVersion, NSAboutPanelOptionCredits, NSAboutPanelOptionVersion,
        NSApplication,
    };
    use objc2_foundation::{NSAttributedString, NSDictionary, NSString, ns_string};

    #[allow(unsafe_code)]
    pub(super) fn show(options: &[AboutOption<'_>]) -> Result<(), String> {
        let mtm =
            MainThreadMarker::new().ok_or("the About panel shows only from the main thread")?;
        let text =
            |value: &str| Retained::into_super(Retained::into_super(NSString::from_str(value)));
        // SAFETY: AppKit exports these keys as immutable strings that live as long as the process.
        let [name_key, version_key, build_key, credits_key, icon_key] = unsafe {
            [
                NSAboutPanelOptionApplicationName,
                NSAboutPanelOptionApplicationVersion,
                NSAboutPanelOptionVersion,
                NSAboutPanelOptionCredits,
                NSAboutPanelOptionApplicationIcon,
            ]
        };
        let mut keys: Vec<&NSString> = Vec::with_capacity(options.len());
        let mut values: Vec<Retained<AnyObject>> = Vec::with_capacity(options.len());
        for option in options {
            let (key, value) = match *option {
                AboutOption::Name(name) => (name_key, text(name)),
                AboutOption::Version(version) => (version_key, text(version)),
                AboutOption::Build(build) => (build_key, text(build)),
                AboutOption::Copyright(copyright) => (ns_string!("Copyright"), text(copyright)),
                AboutOption::Credits(credits) => {
                    let credits = NSAttributedString::from_nsstring(&NSString::from_str(credits));
                    (
                        credits_key,
                        Retained::into_super(Retained::into_super(credits)),
                    )
                }
                AboutOption::Icon(bytes) => {
                    let image = crate::platform::app_icon::decode(bytes)
                        .ok_or("the About panel's icon isn't an image")?;
                    (icon_key, Retained::into_super(Retained::into_super(image)))
                }
            };
            keys.push(key);
            values.push(value);
        }
        let options = NSDictionary::from_retained_objects(&keys, &values);
        // SAFETY: on the main thread, with a dictionary whose keys are AppKit's About panel
        // options and whose values are the types each option documents: strings, an attributed
        // string for the credits and an image for the icon.
        unsafe {
            NSApplication::sharedApplication(mtm).orderFrontStandardAboutPanelWithOptions(&options)
        };
        Ok(())
    }
}

#[cfg(test)]
#[path = "about_panel_tests.rs"]
mod tests;
