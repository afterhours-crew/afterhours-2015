// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{cell::RefCell, path::PathBuf};
use tokio::sync::watch;
mod settings {
    use serde::{Deserialize, Serialize};
    use std::path::PathBuf;
    include!(concat!(env!("OUT_DIR"), "/discord_settings.rs"));
}
use settings::Settings;

mod cli {
    use serde::{Deserialize, Serialize};
    include!(concat!(env!("OUT_DIR"), "/cli.rs"));
}
// The fake implements only the external SDK builder and transport. The actual
// release chooses the application ID, session state, type, text, assets and send.
mod discord_presence {
    use super::*;
    pub mod models {
        use super::*;
        pub enum ActivityType {
            Playing,
        }
        pub struct Activity(pub Value);
        impl Activity {
            pub fn new() -> Self {
                Self(json!({}))
            }
            pub fn activity_type(mut self, _: ActivityType) -> Self {
                self.0["type"] = json!(0);
                self
            }
            pub fn details(mut self, text: &str) -> Self {
                self.0["details"] = json!(text);
                self
            }
            pub fn assets(mut self, f: impl FnOnce(Assets) -> Assets) -> Self {
                self.0["assets"] = f(Assets(json!({}))).0;
                self
            }
        }
        pub struct Assets(Value);
        impl Assets {
            pub fn large_image(mut self, v: &str) -> Self {
                self.0["large_image"] = json!(v);
                self
            }
            pub fn large_text(mut self, v: &str) -> Self {
                self.0["large_text"] = json!(v);
                self
            }
        }
    }
    #[derive(Default)]
    pub(super) struct Sends {
        pub id: u64,
        pub activities: Vec<Value>,
        pub cleared: bool,
    }
    thread_local! {pub(super) static SENDS: RefCell<Sends> = RefCell::default();}
    pub(super) struct Client;
    impl Client {
        pub fn with_error_config(id: u64, _: std::time::Duration, _: Option<()>) -> Self {
            SENDS.with_borrow_mut(|s| s.id = id);
            Self
        }
        pub fn on_connected(&self, f: impl FnOnce(())) {
            f(())
        }
        pub fn on_disconnected(&self, _: impl FnOnce(())) {}
        pub fn start(&mut self) {}
        pub fn set_activity(
            &mut self,
            f: impl FnOnce(models::Activity) -> models::Activity,
        ) -> Result<(), ()> {
            SENDS.with_borrow_mut(|s| s.activities.push(f(models::Activity::new()).0));
            Ok(())
        }
        pub fn clear_activity(&self) -> Result<(), ()> {
            SENDS.with_borrow_mut(|s| s.cleared = true);
            Ok(())
        }
        pub fn shutdown(&self) -> Result<(), ()> {
            Ok(())
        }
    }
}
use discord_presence::models::ActivityType;
include!(concat!(env!("OUT_DIR"), "/discord.rs"));
mod helper {
    use super::{APPLICATION_ID, Activity, discord_presence::Client};
    use serde::{Deserialize, Serialize};
    use std::{
        io::{self, Write},
        sync::{
            Arc,
            atomic::{AtomicBool, AtomicU64, Ordering},
            mpsc,
        },
        time::{Duration, Instant},
    };
    include!(concat!(env!("OUT_DIR"), "/publish.rs"));
    pub(super) fn publish(activity: Activity) {
        let (send, receive) = mpsc::channel();
        send.send(Command::Show(activity)).unwrap();
        send.send(Command::Stop).unwrap();
        let mut reply = Vec::new();
        serve(receive, &mut reply).unwrap();
        assert_eq!(reply, b"ok\nstopped\n");
    }
}
mod identity {
    use serde::Serialize;
    use std::{
        ffi::OsString,
        path::{Path, PathBuf},
    };
    mod pin {
        include!(concat!(env!("OUT_DIR"), "/pin.rs"));
    }
    include!(concat!(env!("OUT_DIR"), "/identity.rs"));
}
pub(super) fn check() {
    let dir = PathBuf::from(std::env::var_os("AFTERHOURS_PROBE_FIXTURE").unwrap());
    let suffix = std::env::consts::EXE_SUFFIX;
    let distinct = dir.join(format!("Afterhours2015Server{suffix}"));
    std::fs::write(&distinct, b"release fixture").unwrap();
    std::fs::write(dir.join(format!("Afterhours{suffix}")), b"legacy fixture").unwrap();
    assert_eq!(
        identity::resolve(None, false, Some(&dir)).unwrap().path,
        distinct
    );
    let report = cli::CliResult::Ok {
        value: json!({"version":1,"session":{
        "id":"local","state":"ready","action":"start","game_running":true}}),
    };
    let (desired, observer) = watch::channel(Desired::Off);
    let mut model = Model {
        enabled: false,
        data_dir: None,
        epoch: 0,
        shutdown: false,
        desired,
    };
    assert_eq!(*observer.borrow(), Desired::Off);
    model.configure(&Settings {
        discord_presence: true,
        ..Default::default()
    });
    model.accept(model.epoch, Activity::local(&Ok(report)));
    let Desired::Show(activity) = *observer.borrow() else {
        panic!("enabled presence did not publish")
    };
    helper::publish(activity);
    discord_presence::SENDS.with_borrow(|sent| {
        assert_eq!(sent.id, 1565749588378259597);
        assert_eq!(
            sent.activities,
            [json!({"type":0,"details":"Playing Afterhours 2015",
            "assets":{"large_image":"afterhours","large_text":"Afterhours 2015"}})]
        );
        assert!(sent.cleared);
    });
}
