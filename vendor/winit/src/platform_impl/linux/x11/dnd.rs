use std::os::raw::*;
use std::path::{Path, PathBuf};
use std::str::Utf8Error;
use std::sync::Arc;

use percent_encoding::percent_decode;
use x11rb::protocol::xproto::{self, ConnectionExt};

use super::atoms::AtomName::None as DndNone;
use super::atoms::*;
use super::{util, CookieResultExt, X11Error, XConnection};

#[derive(Debug, Clone, Copy)]
pub enum DndState {
    Accepted,
    Rejected,
}

#[derive(Debug)]
pub enum DndDataParseError {
    EmptyData,
    InvalidUtf8(#[allow(dead_code)] Utf8Error),
    HostnameSpecified(#[allow(dead_code)] String),
    UnexpectedProtocol(#[allow(dead_code)] String),
}

impl From<Utf8Error> for DndDataParseError {
    fn from(e: Utf8Error) -> Self {
        DndDataParseError::InvalidUtf8(e)
    }
}

pub struct Dnd {
    xconn: Arc<XConnection>,
    // Populated by XdndEnter event handler
    pub version: Option<c_long>,
    pub type_list: Option<Vec<xproto::Atom>>,
    // Populated by XdndPosition event handler
    pub source_window: Option<xproto::Window>,
    // Populated by SelectionNotify event handler (triggered by XdndPosition event handler)
    pub result: Option<Result<Vec<PathBuf>, DndDataParseError>>,
}

impl Dnd {
    pub fn new(xconn: Arc<XConnection>) -> Result<Self, X11Error> {
        Ok(Dnd { xconn, version: None, type_list: None, source_window: None, result: None })
    }

    pub fn reset(&mut self) {
        self.version = None;
        self.type_list = None;
        self.source_window = None;
        self.result = None;
    }

    pub unsafe fn send_status(
        &self,
        this_window: xproto::Window,
        target_window: xproto::Window,
        state: DndState,
    ) -> Result<(), X11Error> {
        let atoms = self.xconn.atoms();
        let (accepted, action) = match state {
            DndState::Accepted => (1, atoms[XdndActionPrivate]),
            DndState::Rejected => (0, atoms[DndNone]),
        };
        self.xconn
            .send_client_msg(target_window, target_window, atoms[XdndStatus] as _, None, [
                this_window,
                accepted,
                0,
                0,
                action as _,
            ])?
            .ignore_error();

        Ok(())
    }

    pub unsafe fn send_finished(
        &self,
        this_window: xproto::Window,
        target_window: xproto::Window,
        state: DndState,
    ) -> Result<(), X11Error> {
        let atoms = self.xconn.atoms();
        let (accepted, action) = match state {
            DndState::Accepted => (1, atoms[XdndActionPrivate]),
            DndState::Rejected => (0, atoms[DndNone]),
        };
        self.xconn
            .send_client_msg(target_window, target_window, atoms[XdndFinished] as _, None, [
                this_window,
                accepted,
                action as _,
                0,
                0,
            ])?
            .ignore_error();

        Ok(())
    }

    pub unsafe fn get_type_list(
        &self,
        source_window: xproto::Window,
    ) -> Result<Vec<xproto::Atom>, util::GetPropertyError> {
        let atoms = self.xconn.atoms();
        self.xconn.get_property(
            source_window,
            atoms[XdndTypeList],
            xproto::Atom::from(xproto::AtomEnum::ATOM),
        )
    }

    pub unsafe fn convert_selection(&self, window: xproto::Window, time: xproto::Timestamp) {
        let atoms = self.xconn.atoms();
        self.xconn
            .xcb_connection()
            .convert_selection(
                window,
                atoms[XdndSelection],
                atoms[TextUriList],
                atoms[XdndSelection],
                time,
            )
            .expect_then_ignore_error("Failed to send XdndSelection event")
    }

    pub unsafe fn read_data(
        &self,
        window: xproto::Window,
    ) -> Result<Vec<c_uchar>, util::GetPropertyError> {
        let atoms = self.xconn.atoms();
        self.xconn.get_property(window, atoms[XdndSelection], atoms[TextUriList])
    }

    pub fn parse_data(data: &[c_uchar]) -> Result<Vec<PathBuf>, DndDataParseError> {
        if !data.is_empty() {
            let mut path_list = Vec::new();
            let decoded = percent_decode(data).decode_utf8()?.into_owned();
            for uri in decoded.split("\r\n").filter(|u| !u.is_empty()) {
                // The format is specified as protocol://host/path
                // However, it's typically simply protocol:///path
                let path_str = if uri.starts_with("file://") {
                    let path_str = uri.replace("file://", "");
                    if !path_str.starts_with('/') {
                        // A hostname is specified
                        // Supporting this case is beyond the scope of my mental health
                        return Err(DndDataParseError::HostnameSpecified(path_str));
                    }
                    path_str
                } else {
                    // Only the file protocol is supported
                    return Err(DndDataParseError::UnexpectedProtocol(uri.to_owned()));
                };

                // A path that does not resolve (a broken symlink, a file removed since the drag
                // began, a path this process cannot reach) is still what the source dropped, so it
                // is delivered as given, as the other platforms deliver it.
                let path = Path::new(&path_str);
                path_list.push(path.canonicalize().unwrap_or_else(|_| path.to_path_buf()));
            }
            Ok(path_list)
        } else {
            Err(DndDataParseError::EmptyData)
        }
    }

    /// The answer `XdndFinished` gives for a drop whose data parsed to `result` (`None` if it never
    /// arrived): accepted only when the drop delivered paths, so a source does not report a drop
    /// that nothing received as taken.
    pub fn finish_state(result: Option<&Result<Vec<PathBuf>, DndDataParseError>>) -> DndState {
        match result {
            Some(Ok(paths)) if !paths.is_empty() => DndState::Accepted,
            Some(Ok(_)) | Some(Err(_)) | None => DndState::Rejected,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{Dnd, DndState};

    #[test]
    fn a_path_that_does_not_resolve_is_delivered_as_given_beside_the_rest_of_its_list() {
        let dir = std::env::temp_dir().canonicalize().expect("the temporary directory resolves");
        let existing = dir.join(format!("winit-dnd-existing-{}", std::process::id()));
        std::fs::write(&existing, b"").expect("write the existing file");
        let missing_name = format!("winit dnd missing {}", std::process::id());
        let missing = dir.join(&missing_name);
        assert!(!missing.exists());

        // The existing file is offered through `.`, which resolving removes; the missing one is
        // percent-encoded, as a URI list carries it.
        let list = format!(
            "file://{}/./{}\r\nfile://{}/{}\r\n",
            dir.display(),
            existing.file_name().unwrap().to_str().unwrap(),
            dir.display(),
            missing_name.replace(' ', "%20"),
        );
        let parsed = Dnd::parse_data(list.as_bytes());
        std::fs::remove_file(&existing).expect("remove the existing file");

        assert_eq!(parsed.expect("the list parses"), vec![existing, missing]);
    }

    #[test]
    fn a_drop_is_finished_as_accepted_only_when_it_delivered_paths() {
        let delivered = Ok(vec![PathBuf::from("/dropped")]);
        assert!(matches!(Dnd::finish_state(Some(&delivered)), DndState::Accepted));

        // Each of these fails or empties the whole list, a file entry beside a foreign one included.
        for data in [
            &b""[..],
            b"\r\n",
            b"http://example.com/a\r\n",
            b"file://host.example/a\r\n",
            b"file:///a\r\nfile://host.example/b\r\n",
            b"file:///%FF\r\n",
        ] {
            let parsed = Dnd::parse_data(data);
            assert!(
                matches!(Dnd::finish_state(Some(&parsed)), DndState::Rejected),
                "{:?} delivers {parsed:?} and must not be finished as accepted",
                String::from_utf8_lossy(data),
            );
        }
        // The data never arrived, so nothing was delivered.
        assert!(matches!(Dnd::finish_state(None), DndState::Rejected));
    }
}
