// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A real selected HTTP endpoint, with a different, unused local endpoint.
use crate::{AppHandle, AppState, settings};
use settings::Settings;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    rc::Rc,
    time::Duration,
};

// Only the WebView's response container is a stand-in. The release handles the
// request path, selects the endpoint, authenticates the HTTP GET and reads the body.
mod tauri {
    pub(super) mod http {
        #[derive(Default)]
        pub struct Response<T> {
            pub status: u16,
            pub mime: String,
            pub body: T,
        }
        impl Response<Vec<u8>> {
            pub fn builder() -> Self {
                Self::default()
            }
            pub fn status(mut self, code: u16) -> Self {
                self.status = code;
                self
            }
            pub fn header(mut self, key: &str, value: &str) -> Self {
                assert_eq!(key, "Content-Type");
                self.mime = value.to_owned();
                self
            }
            pub fn body(mut self, data: Vec<u8>) -> Result<Self, ()> {
                self.body = data;
                Ok(self)
            }
        }
    }
}
include!(concat!(env!("OUT_DIR"), "/images.rs"));

pub(super) fn check(id: &str) {
    let file = if id == "LCH-MAP-001" {
        "map-images/selected-fingerprint/0-0-0.png"
    } else {
        "car-images/selected-fingerprint/car.png"
    };
    let directory = std::path::PathBuf::from(std::env::var_os("AFTERHOURS_PROBE_FIXTURE").unwrap());
    let image = std::fs::read(directory.join("server.png")).unwrap();
    let selected = TcpListener::bind("127.0.0.1:0").unwrap();
    let local = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = selected.local_addr().unwrap();
    let token = "a".repeat(64);
    let config = Settings {
        server: Some(settings::RemoteServer {
            url: format!("http://{address}"),
            token: token.clone(),
        }),
        local_api: Some(settings::LocalApi {
            port: local.local_addr().unwrap().port(),
            token: "b".repeat(64),
        }),
        ..Default::default()
    };
    let app = AppHandle(
        Default::default(),
        Rc::new(AppState {
            settings: config,
            ..Default::default()
        }),
    );
    let serving = std::thread::spawn(move || {
        let (mut client, _) = selected.accept().unwrap();
        let mut lines = BufReader::new(&client).lines().map(Result::unwrap);
        assert_eq!(
            lines.next().unwrap(),
            format!("GET /v1/content/{file} HTTP/1.1")
        );
        assert!(
            lines
                .take_while(|line| !line.is_empty())
                .any(|line| line == format!("Authorization: Bearer {token}"))
        );
        write!(
            client,
            "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\n\r\n",
            image.len()
        )
        .unwrap();
        client.write_all(&image).unwrap();
    });
    let response = content_response(&app, &format!("content/{file}"));
    assert_eq!(response.status, 200);
    assert_eq!(response.mime, "image/png");
    std::fs::write(directory.join("response.png"), response.body).unwrap();
    serving.join().unwrap();
    local.set_nonblocking(true).unwrap();
    assert_eq!(
        local.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}
