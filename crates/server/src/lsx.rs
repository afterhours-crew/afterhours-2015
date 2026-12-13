// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Optional loopback LSX edge using the backend's current account identity.
use crate::{
    Failure,
    seeds::{OsSeeds, fresh},
};
use nfs_lsx::{
    message::Profile,
    session::{Config, Event, Launcher, Phase},
};
use std::{
    io::{Read, Seek, SeekFrom},
    net::{IpAddr, Ipv4Addr},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::watch,
    task::JoinSet,
};
use tracing::{info, warn};

pub fn profile(identity: &nfs_services::authentication::Identity) -> Profile {
    Profile {
        user_id: identity.account_id() as u64,
        persona_id: identity.persona_id() as u64,
        persona: identity.name().to_owned(),
        avatar_id: String::new(),
    }
}

/// The SDK opens ResourcePath on the game's own PC. Only a same-machine
/// connection can use this file. Image IDs from requests never become paths.
fn local_avatar(path: &Path) -> Option<String> {
    let path_text = path.to_str()?;
    if !path.is_absolute() || path_text.chars().any(char::is_control) {
        return None;
    }
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || !(57..=384 * 1024).contains(&meta.len()) {
        return None;
    }
    let mut file = std::fs::File::open(path).ok()?;
    let mut header = [0; 24];
    file.read_exact(&mut header).ok()?;
    let mut end = [0; 12];
    file.seek(SeekFrom::End(-12)).ok()?;
    file.read_exact(&mut end).ok()?;
    (header == *b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x01\x00\x00\x00\x01\x00"
        && end == *b"\0\0\0\0IEND\xae\x42\x60\x82")
        .then(|| path_text.to_owned())
}

fn config_for_client(
    profile: &Profile,
    avatar: Option<&Path>,
    local: IpAddr,
    peer: IpAddr,
) -> Config {
    let mut config = Config::for_profile(profile.clone());
    if let Some(name) = crate::identity::launcher_name() {
        config.profile.persona = name;
    }
    if (peer.is_loopback() || peer == local)
        && let Some(path) = avatar.and_then(local_avatar)
    {
        config.profile.avatar_id = format!("user:{}", profile.user_id);
        config.avatar_path = Some(path);
    }
    config
}

/// Listen for the game's launcher services on `listen` (`127.0.0.1` unless
/// the operator chose another address).
pub async fn bind(listen: Ipv4Addr, port: u16) -> Result<TcpListener, Failure> {
    TcpListener::bind((listen, port))
        .await
        .map_err(|_| Failure::Io)
}

pub async fn serve(
    listener: TcpListener,
    profile: Profile,
    idle: Duration,
    shutdown: watch::Receiver<bool>,
) -> Result<(), Failure> {
    let avatar = std::env::var_os("AFTERHOURS_PLAYER_AVATAR").map(PathBuf::from);
    serve_with_avatar(listener, profile, idle, shutdown, avatar).await
}

async fn serve_with_avatar(
    listener: TcpListener,
    profile: Profile,
    idle: Duration,
    mut shutdown: watch::Receiver<bool>,
    avatar: Option<PathBuf>,
) -> Result<(), Failure> {
    let mut tasks = JoinSet::new();
    let mut next_connection = 1u32;
    let local = listener.local_addr().map_err(|_| Failure::Io)?.ip();
    let result = loop {
        if *shutdown.borrow() {
            break Ok(());
        }
        tokio::select! {
            _ = shutdown.changed() => { break Ok(()); }
            Some(result) = tasks.join_next(), if !tasks.is_empty() => {
                if result.is_err() { break Err(Failure::Io); }
            }
            accepted = listener.accept() => {
                let (stream, peer) = match accepted {
                    Ok(value) => value,
                    Err(_) => break Err(Failure::Io),
                };
                if !crate::net::serves(local, peer.ip()) || tasks.len() >= 4 { continue; }
                let entropy = match fresh::<48>(&mut OsSeeds) {
                    Ok(value) => value,
                    Err(error) => break Err(error),
                };
                let config = config_for_client(&profile, avatar.as_deref(), local, peer.ip());
                let number = next_connection;
                next_connection = next_connection.wrapping_add(1);
                tasks.spawn(async move { connection(stream, config, entropy, idle, number).await; });
            }
        }
    };
    tasks.shutdown().await;
    result
}

struct Entropy {
    bytes: [u8; 48],
    offset: usize,
}
impl nfs_lsx::session::Random for Entropy {
    fn fill(&mut self, bytes: &mut [u8]) {
        bytes.copy_from_slice(&self.bytes[self.offset..self.offset + bytes.len()]);
        self.offset += bytes.len();
    }
}

async fn connection(
    mut stream: TcpStream,
    config: Config,
    entropy: [u8; 48],
    idle: Duration,
    number: u32,
) {
    let mut unsupported = crate::diagnostics::Unsupported::new("lsx", number);
    let (mut launcher, first) = Launcher::new(
        config,
        &mut Entropy {
            bytes: entropy,
            offset: 0,
        },
    );
    if write(&mut stream, &first.send).await.is_err() {
        return;
    }
    let mut buffer = [0; 8192];
    let mut deadline = Some(tokio::time::Instant::now() + idle);
    loop {
        // Established SDK connections have no periodic heartbeat. Bound the
        // handshake and each partial frame, not the time between requests.
        let read = match deadline {
            Some(end) => tokio::time::timeout_at(end, stream.read(&mut buffer))
                .await
                .unwrap_or_else(|_| Err(std::io::ErrorKind::TimedOut.into())),
            None => stream.read(&mut buffer).await,
        };
        let count = match read {
            Ok(n) if n != 0 => n,
            _ => break,
        };
        let output = launcher.receive(&buffer[..count]);
        if launcher.phase() == Phase::Established {
            if buffer[count - 1] == 0 {
                deadline = None;
            } else if deadline.is_none() || buffer[..count].contains(&0) {
                deadline = Some(tokio::time::Instant::now() + idle);
            }
        }
        for event in &output.events {
            match event {
                Event::HandshakeAccepted { .. } => {
                    info!(connection = number, "LSX handshake accepted")
                }
                Event::Answered { request, id } => {
                    info!(connection = number, request, id, "LSX answered")
                }
                Event::Unsupported { name, id } => {
                    unsupported.record_correlated(method_label(name), Some(*id))
                }
                Event::Malformed(_) | Event::ChallengeMismatch => {
                    warn!(connection = number, "LSX rejected input")
                }
                _ => {}
            }
        }
        if write(&mut stream, &output.send).await.is_err() || launcher.phase() == Phase::Rejected {
            break;
        }
    }
    info!(connection = number, phase=?launcher.phase(), stats=?launcher.stats(), "LSX disconnected");
}

fn method_label(name: &str) -> String {
    if !name.is_empty()
        && name.len() <= 64
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        name.to_owned()
    } else {
        "<invalid-method-name>".to_owned()
    }
}

async fn write(stream: &mut TcpStream, frames: &[Vec<u8>]) -> std::io::Result<()> {
    tokio::time::timeout(Duration::from_secs(5), async {
        for frame in frames {
            stream.write_all(frame).await?;
        }
        Ok(())
    })
    .await
    .map_err(|_| std::io::Error::from(std::io::ErrorKind::TimedOut))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_method_labels_are_bounded_and_correlated_without_log_injection() {
        assert_eq!(method_label("QueryFriends"), "QueryFriends");
        for name in [
            "",
            "request\nsecret",
            "request?token=secret",
            &"a".repeat(65),
        ] {
            assert_eq!(method_label(name), "<invalid-method-name>");
        }
        let output = crate::diagnostics::testing::capture(|| {
            let mut diagnostics = crate::diagnostics::Unsupported::new("lsx", 9);
            diagnostics.record_correlated(method_label("QueryFriends"), Some(123));
            diagnostics.record_correlated(method_label("QueryFriends"), Some(124));
        });
        assert_eq!(output.matches("WARN").count(), 1, "{output}");
        assert!(output.contains("correlation=Some(123)"), "{output}");
        assert!(output.contains("suppressed_total=1"), "{output}");
    }
    use nfs_lsx::{
        cipher::{self, Aes128},
        frame,
        message::{Envelope, Kind},
        xml::Element,
    };

    async fn read_frame(stream: &mut TcpStream) -> Vec<u8> {
        tokio::time::timeout(Duration::from_secs(2), async {
            let mut bytes = Vec::new();
            loop {
                let byte = stream.read_u8().await.unwrap();
                if byte == 0 {
                    return bytes;
                }
                bytes.push(byte);
                assert!(bytes.len() < frame::MAX_FRAME);
            }
        })
        .await
        .unwrap()
    }
    async fn connect(address: std::net::SocketAddr) -> (TcpStream, Aes128) {
        let mut stream = TcpStream::connect(address).await.unwrap();
        let hello = Envelope::parse(&read_frame(&mut stream).await).unwrap();
        let key = cipher::lower_hex(&[7; 16]);
        let zero = Aes128::parameter_zero();
        let response = zero
            .encode_hex(hello.payload.attr("key").unwrap().as_bytes())
            .unwrap();
        let request = Envelope {
            kind: Kind::Request,
            sender: None,
            recipient: Some("EALS".into()),
            id: 1,
            payload: Element::new("ChallengeResponse")
                .attribute("response", &response)
                .attribute("key", &key)
                .child(Element::new("ContentId").text("test"))
                .child(Element::new("Title").text("test"))
                .child(Element::new("MultiplayerId").text("test"))
                .child(Element::new("Language").text("en_US"))
                .child(Element::new("Version").text("9.10.1.7")),
        };
        stream
            .write_all(&frame::encode(request.to_xml().as_bytes()).unwrap())
            .await
            .unwrap();
        let accepted = Envelope::parse(&read_frame(&mut stream).await).unwrap();
        let cipher = Aes128::for_parameter(cipher::transport_parameter(
            accepted.payload.attr("response").unwrap().as_bytes(),
        ));
        (stream, cipher)
    }
    async fn request(
        stream: &mut TcpStream,
        cipher: &Aes128,
        payload: Element,
        id: u64,
    ) -> Envelope {
        let request = Envelope {
            kind: Kind::Request,
            sender: None,
            recipient: Some("EbisuSDK".into()),
            id,
            payload,
        };
        let encoded = cipher.encode_hex(request.to_xml().as_bytes()).unwrap();
        // A real split read must preserve framing and transport state.
        let wire = frame::encode(encoded.as_bytes()).unwrap();
        stream.write_all(&wire[..3]).await.unwrap();
        stream.write_all(&wire[3..]).await.unwrap();
        Envelope::parse(
            &cipher
                .decode_hex(&read_frame(stream).await)
                .unwrap()
                .visible,
        )
        .unwrap()
    }
    #[tokio::test]
    async fn loopback_uses_account_identity_and_shutdown_closes_active_clients() {
        let account = nfs_storage::AccountId::from_owned_config([9; 16]).unwrap();
        let identity =
            nfs_services::authentication::Identity::new(account, 101, 202, "Local driver".into())
                .unwrap();
        let listener = bind(Ipv4Addr::LOCALHOST, 0).await.unwrap();
        let address = listener.local_addr().unwrap();
        assert!(address.ip().is_loopback());
        let (stop, shutdown) = watch::channel(false);
        let server = tokio::spawn(serve(
            listener,
            profile(&identity),
            Duration::from_secs(2),
            shutdown,
        ));
        let (mut stream, cipher) = connect(address).await;
        let reply = request(
            &mut stream,
            &cipher,
            Element::new("GetProfile").attribute("index", "0"),
            2,
        )
        .await;
        assert_eq!(reply.payload.attr("UserId"), Some("202"));
        assert_eq!(reply.payload.attr("PersonaId"), Some("101"));
        assert_eq!(reply.payload.attr("Persona"), Some("Local driver"));
        let auth = || {
            Element::new("GetAuthCode")
                .attribute("ClientId", "local")
                .attribute("Scope", "")
        };
        let first = request(&mut stream, &cipher, auth(), 3).await;
        let (mut second, cipher2) = connect(address).await;
        let second_code = request(&mut second, &cipher2, auth(), 2).await;
        assert_ne!(
            first.payload.attr("value"),
            second_code.payload.attr("value")
        );
        assert_eq!(first.payload.attr("value").unwrap().len(), 64);
        stop.send(true).unwrap();
        tokio::time::timeout(Duration::from_secs(2), server)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), stream.read_u8())
                .await
                .unwrap()
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::UnexpectedEof
        );
        assert!(TcpListener::bind(address).await.is_ok());
    }
    // Spec: LCH-AVT-001
    // Spec: LCH-AVT-002
    #[tokio::test]
    async fn local_driver_can_open_the_returned_picture_and_reconnect_after_removal() {
        let png = include_bytes!("../tests/fixtures/driver-avatar.png");
        let path =
            std::env::temp_dir().join(format!("afterhours-picture & {}.png", std::process::id()));
        std::fs::write(&path, png).unwrap();
        let profile = Profile {
            user_id: 202,
            persona_id: 101,
            persona: "Driver".into(),
            avatar_id: String::new(),
        };
        let host = IpAddr::from([192, 0, 2, 1]);
        let remote = config_for_client(&profile, Some(&path), host, IpAddr::from([192, 0, 2, 2]));
        assert!(remote.avatar_path.is_none() && remote.profile.avatar_id.is_empty());

        let listener = bind(Ipv4Addr::LOCALHOST, 0).await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, shutdown) = watch::channel(false);
        let server = tokio::spawn(serve_with_avatar(
            listener,
            profile,
            Duration::from_secs(2),
            shutdown,
            Some(path.clone()),
        ));
        let (mut client, cipher) = connect(address).await;
        let get_profile = || Element::new("GetProfile").attribute("index", "0");
        let image = |id| {
            Element::new("QueryImage")
                .attribute("ImageId", id)
                .attribute("Width", "64")
                .attribute("Height", "64")
        };
        let player = request(&mut client, &cipher, get_profile(), 2).await;
        let id = player.payload.attr("AvatarId").unwrap();
        assert_eq!(id, "user:202");
        let reply = request(&mut client, &cipher, image(id), 3).await;
        assert_eq!(reply.payload.name, "QueryImageResponse");
        assert_eq!(reply.payload.attr("Result"), Some("0"));
        let resource = reply.payload.first("Image").unwrap();
        assert_eq!(resource.attr("ImageId"), Some(id));
        assert_eq!(resource.attr("Width"), Some("256"));
        assert_eq!(resource.attr("Height"), Some("256"));
        assert_eq!(resource.attr("ResourcePath"), path.to_str());
        assert_eq!(
            std::fs::read(resource.attr("ResourcePath").unwrap()).unwrap(),
            png
        );
        let other = request(&mut client, &cipher, image("user:203"), 4).await;
        assert!(other.payload.children.is_empty());

        std::fs::write(&path, &png[..24]).unwrap();
        assert!(local_avatar(&path).is_none());
        std::fs::remove_file(&path).unwrap();
        let (mut client, cipher) = connect(address).await;
        let player = request(&mut client, &cipher, get_profile(), 2).await;
        assert_eq!(player.payload.attr("AvatarId"), Some(""));
        let reply = request(&mut client, &cipher, image(id), 3).await;
        assert!(reply.payload.children.is_empty());
        stop.send(true).unwrap();
        server.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn connection_limit_rejects_excess_clients_and_recovers_closed_slots() {
        let listener = bind(Ipv4Addr::LOCALHOST, 0).await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, shutdown) = watch::channel(false);
        let server = tokio::spawn(serve(
            listener,
            Profile {
                user_id: 1,
                persona_id: 2,
                persona: "Test".into(),
                avatar_id: String::new(),
            },
            Duration::from_secs(30),
            shutdown,
        ));
        let mut clients = Vec::new();
        for _ in 0..4 {
            let mut stream = TcpStream::connect(address).await.unwrap();
            let hello = Envelope::parse(&read_frame(&mut stream).await).unwrap();
            assert_eq!(hello.payload.name, "Challenge");
            clients.push(stream);
        }
        let mut excess = TcpStream::connect(address).await.unwrap();
        let mut byte = [0];
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(2), excess.read(&mut byte))
                .await
                .unwrap()
                .unwrap(),
            0
        );
        drop(clients.pop().unwrap());
        // Accept and task completion are independently scheduled. A connection
        // may still be refused until the closed client's task has been reaped.
        let mut replacement = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let mut candidate = TcpStream::connect(address).await.unwrap();
                if candidate.read(&mut byte).await.unwrap() == 1 {
                    assert_eq!(byte, [b'<']);
                    break candidate;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let mut greeting = vec![b'<'];
        greeting.extend(read_frame(&mut replacement).await);
        assert_eq!(
            Envelope::parse(&greeting).unwrap().payload.name,
            "Challenge"
        );
        stop.send(true).unwrap();
        tokio::time::timeout(Duration::from_secs(2), server)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn established_idle_survives_but_partial_frame_has_a_deadline() {
        let listener = bind(Ipv4Addr::LOCALHOST, 0).await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, shutdown) = watch::channel(false);
        let server = tokio::spawn(serve(
            listener,
            Profile {
                user_id: 1,
                persona_id: 2,
                persona: "Test".into(),
                avatar_id: String::new(),
            },
            Duration::from_millis(200),
            shutdown,
        ));
        let (mut stream, cipher) = connect(address).await;
        tokio::time::sleep(Duration::from_millis(400)).await;
        let reply = request(
            &mut stream,
            &cipher,
            Element::new("GetProfile").attribute("index", "0"),
            2,
        )
        .await;
        assert_eq!(reply.payload.attr("Persona"), Some("Test"));
        stream.write_all(b"aa").await.unwrap();
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(2), stream.read_u8())
                .await
                .unwrap()
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::UnexpectedEof
        );
        stop.send(true).unwrap();
        tokio::time::timeout(Duration::from_secs(2), server)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn idle_incomplete_handshake_is_closed() {
        let listener = bind(Ipv4Addr::LOCALHOST, 0).await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, shutdown) = watch::channel(false);
        let server = tokio::spawn(serve(
            listener,
            Profile {
                user_id: 1,
                persona_id: 2,
                persona: "Test".into(),
                avatar_id: String::new(),
            },
            Duration::from_millis(30),
            shutdown,
        ));
        let mut stream = TcpStream::connect(address).await.unwrap();
        let _ = read_frame(&mut stream).await;
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(2), stream.read_u8())
                .await
                .unwrap()
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::UnexpectedEof
        );
        stop.send(true).unwrap();
        tokio::time::timeout(Duration::from_secs(2), server)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }
}
