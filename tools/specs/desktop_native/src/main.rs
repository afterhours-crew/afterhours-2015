// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Run native release decisions with recording handles in place of the OS and Discord SDK.
use std::{cell::RefCell, path::Path, rc::Rc, sync::atomic::AtomicBool};
mod detect {
    use serde::Serialize;
    use std::path::{Path, PathBuf};
    include!(concat!(env!("OUT_DIR"), "/detect.rs"));
}
mod settings {
    use serde::{Deserialize, Serialize};
    use std::path::{Path, PathBuf};
    include!(concat!(env!("OUT_DIR"), "/settings.rs"));
    pub(super) fn initial(dir: &Path) -> Settings {
        read(&dir.join("settings.json"))
    }
}
mod connection {
    use serde::Deserialize;
    use std::{
        io::{Read, Write},
        net::{SocketAddr, TcpStream},
        time::Duration,
    };
    include!(concat!(env!("OUT_DIR"), "/http.rs"));
    include!(concat!(env!("OUT_DIR"), "/connection.rs"));
    pub(super) fn stop_then_close(app: super::AppHandle) {
        app.0.borrow_mut().stopped = true;
    }
}
#[derive(Default)]
struct Calls {
    exit: Option<i32>,
    stopped: bool,
    events: Vec<String>,
    logs: Vec<String>,
}
#[derive(Clone, Default)]
struct AppHandle(Rc<RefCell<Calls>>, Rc<AppState>);
impl AppHandle {
    fn try_state<T: std::any::Any>(&self) -> Option<&T> {
        (self.1.as_ref() as &dyn std::any::Any).downcast_ref()
    }
    fn exit(&self, code: i32) {
        self.0.borrow_mut().exit = Some(code);
    }
    fn emit(&self, event: &str, _: ()) -> Result<(), ()> {
        self.0.borrow_mut().events.push(event.to_owned());
        Ok(())
    }
}
#[derive(Default)]
struct AppState {
    closing: AtomicBool,
    settings: settings::Settings,
}
impl AppState {
    fn settings(&self) -> settings::Settings {
        self.settings.clone()
    }
}
include!(concat!(env!("OUT_DIR"), "/endpoint.rs"));
mod pictures;
mod portable {
    use std::path::Path;
    include!(concat!(env!("OUT_DIR"), "/portable.rs"));
}
type State<'a, T> = &'a T;
mod connlog {
    pub(super) fn record(app: &super::AppHandle, _: &str, message: &str, _: String) {
        app.0.borrow_mut().logs.push(message.to_owned());
    }
}
// The real Tauri State handle clones a borrowed handle; the fixture uses a reference.
#[allow(noop_method_call)]
mod servers {
    use super::{AppHandle, State, connection, connlog};
    use serde::{Deserialize, Serialize};
    include!(concat!(env!("OUT_DIR"), "/servers.rs"));
    pub(super) fn in_use_label(_: &crate::AppState) -> (String, String) {
        ("selected".into(), "Selected".into())
    }
    fn set_close_action(
        _: AppHandle,
        _: State<'_, crate::AppState>,
        _: CloseAction,
    ) -> Result<(), String> {
        panic!("keep-once must not persist a preference")
    }
}
#[cfg(discord_release)]
mod presence;

fn main() {
    let id = std::env::args().nth(1).expect("scenario ID");
    let install = Path::new("supported/game");
    let outside = Path::new("installed/launcher");
    let exists = |path: &Path| path == install.join("NFS16.exe");
    match id.as_str() {
        "LCH-MAP-001" | "LCH-UPD-004" => pictures::check(&id),
        "LCH-UPD-001" | "LCH-UPD-009" | "LCH-UPD-010" | "LCH-UPD-008" => {
            let dir = std::env::var_os("AFTERHOURS_PROBE_FIXTURE")
                .expect("project-local temporary fixture");
            let dir = Path::new(&dir);
            assert!(!settings::initial(dir).first_run_done);
            assert!(!portable::is_portable(Some(dir)));
            std::fs::write(dir.join("portable.txt"), "portable launcher fixture").unwrap();
            assert!(portable::is_portable(Some(dir)));
            assert_eq!(
                connection::close_plan(None, false, false),
                connection::ClosePlan::Close
            );

            assert_eq!(
                detect::game_folder(Some(outside), None, exists).source,
                detect::GameSource::None
            );
            assert_eq!(
                detect::game_folder(Some(outside), Some(install), exists)
                    .path
                    .as_deref(),
                Some(install)
            );
        }
        "LCH-UPD-002" => {
            let folder = detect::game_folder(Some(install), None, exists);
            assert_eq!(folder.source, detect::GameSource::LauncherFolder);
            assert_eq!(folder.path.as_deref(), Some(install));
        }
        "LCH-UPD-006" => {
            assert_eq!(
                connection::close_plan(None, true, false),
                connection::ClosePlan::StopThenClose
            );
            assert_eq!(
                connection::close_choice(true, servers::CloseAction::default()),
                connection::CloseChoice::Ask
            );
            let app = AppHandle::default();
            let state = AppState::default();
            servers::close_decision(app.clone(), &state, true, false).unwrap();
            let calls = app.0.borrow();
            assert_eq!(calls.exit, Some(0));
            assert!(!calls.stopped && calls.events.is_empty());
            assert!(!state.closing.load(std::sync::atomic::Ordering::SeqCst));
        }
        #[cfg(discord_release)]
        "FRM-PRES-001" => presence::check(),
        _ => panic!("no native release probe for {id}"),
    }
    println!("checked {id}");
}
