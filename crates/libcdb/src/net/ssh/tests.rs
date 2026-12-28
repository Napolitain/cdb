#![allow(clippy::unused_async_trait_impl)] // The server of russh is asynchronous.

use std::{
    io,
    net::Ipv4Addr,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

use russh::{
    Channel, MethodKind, MethodSet,
    keys::{HashAlg, PrivateKey, ssh_key::private::Ed25519Keypair},
    server::{self, Auth, ChannelOpenHandle, Msg, Response},
};

use super::{Login, connect};
use crate::{
    fake::FakeCamera,
    net::{
        Connection, Identity,
        tests::{Manner, serve},
    },
    ptp::{Result, Session},
};

/// The SSH side of a simulated camera.
#[derive(Clone)]
struct Door {
    /// Port behind which its PTP/IP is.
    inside: u16,
    questions: bool,
    log: Arc<Mutex<Vec<String>>>,
}

impl Door {
    fn note(&self, what: String) {
        if let Ok(mut log) = self.log.lock() {
            log.push(what);
        }
    }
}

impl server::Handler for Door {
    type Error = russh::Error;

    async fn auth_password(
        &mut self,
        user: &str,
        password: &str,
    ) -> std::result::Result<Auth, Self::Error> {
        self.note(format!("password {user} {password}"));
        Ok(if password == "secret" {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        user: &str,
        _: &str,
        response: Option<Response<'a>>,
    ) -> std::result::Result<Auth, Self::Error> {
        if !self.questions {
            let proceed_with_methods = Some(MethodSet::from(&[MethodKind::Password][..]));
            return Ok(Auth::Reject {
                proceed_with_methods,
                partial_success: false,
            });
        }
        let Some(mut response) = response else {
            return Ok(Auth::Partial {
                name: "".into(),
                instructions: "".into(),
                prompts: vec![("Password:".into(), false)].into(),
            });
        };
        let answer = response.next().unwrap_or_default();
        self.note(format!(
            "answer {user} {}",
            String::from_utf8_lossy(&answer)
        ));
        Ok(if answer[..] == b"secret"[..] {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }

    async fn channel_open_direct_tcpip(
        &mut self,
        channel: Channel<Msg>,
        host: &str,
        port: u32,
        _: &str,
        _: u32,
        reply: ChannelOpenHandle,
        _: &mut server::Session,
    ) -> std::result::Result<(), Self::Error> {
        self.note(format!("open {host}:{port}"));
        let mut inside = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, self.inside)).await?;
        reply.accept().await;
        tokio::spawn(async move {
            let _ = tokio::io::copy_bidirectional(&mut channel.into_stream(), &mut inside).await;
        });
        Ok(())
    }
}

fn key() -> PrivateKey {
    PrivateKey::from(Ed25519Keypair::from_seed(&[3; 32]))
}

fn fingerprint() -> String {
    key().public_key().fingerprint(HashAlg::Sha256).to_string()
}

/// Lets one computer in, and returns the port.
fn door(door: Door) -> io::Result<u16> {
    let (ready, port) = mpsc::channel();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    thread::spawn(move || {
        runtime.block_on(async {
            let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
            let _ = ready.send(listener.local_addr()?.port());
            let mut config = server::Config::default();
            config.keys = vec![key()];
            config.auth_rejection_time = Duration::ZERO;
            let stream = listener.accept().await?.0;
            if let Ok(session) = server::run_stream(Arc::new(config), stream, door).await {
                let _ = session.await;
            }
            io::Result::Ok(())
        })
    });
    port.recv().map_err(io::Error::other)
}

fn enter(port: u16, trusted: &str, password: &str) -> io::Result<Connection> {
    let login = Login {
        user: "me".to_owned(),
        password: password.to_owned(),
    };
    assert!(!format!("{login:?}").contains(password));
    let identity = Identity {
        id: [7; 16],
        name: "me".to_owned(),
    };
    connect(("127.0.0.1", port), trusted, login, &identity)
}

#[test]
fn the_camera_is_used_through_the_tunnel() -> Result<()> {
    for questions in [true, false] {
        let (inside, camera) = serve(FakeCamera::a7r5(), Manner::Good)?;
        let log = Arc::default();
        let port = door(Door {
            inside,
            questions,
            log: Arc::clone(&log),
        })?;
        let mut session = Session::open(enter(port, &fingerprint(), "secret")?)?;
        assert_eq!(session.device_info()?.model, "ILCE-7RM5");
        session.close()?;
        // It learns that the computer left.
        assert_eq!(
            camera.join().unwrap_or_default().requests,
            [0x1002, 0x1001, 0x1003]
        );
        let first = if questions {
            "answer me secret"
        } else {
            "password me secret"
        };
        let log = log.lock().map(|log| log.clone()).unwrap_or_default();
        assert_eq!(log, [first, "open localhost:15740", "open localhost:15740"]);
    }
    Ok(())
}

#[test]
fn another_camera_never_gets_the_password() -> io::Result<()> {
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let port = door(Door {
        inside: 1,
        questions: true,
        log: Arc::clone(&log),
    })?;
    let error = enter(port, "SHA256:other", "secret").err();
    let error = error.map(|error| (error.kind(), error.to_string()));
    assert!(error.is_some_and(|(kind, text)| {
        kind == io::ErrorKind::PermissionDenied && text.contains("No password was sent")
    }));
    assert!(log.lock().is_ok_and(|log| log.is_empty()));
    Ok(())
}

#[test]
fn the_fingerprint_is_found_without_logging_in() -> io::Result<()> {
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let port = door(Door {
        inside: 1,
        questions: true,
        log: Arc::clone(&log),
    })?;
    assert_eq!(super::fingerprint(("127.0.0.1", port))?, fingerprint());
    assert!(log.lock().is_ok_and(|log| log.is_empty()));
    // Nothing listens there any more.
    assert!(super::fingerprint(("127.0.0.1", port)).is_err());
    Ok(())
}

#[test]
fn a_wrong_password_is_an_error() -> io::Result<()> {
    for questions in [true, false] {
        let port = door(Door {
            inside: 1,
            questions,
            log: Arc::default(),
        })?;
        let error = enter(port, &fingerprint(), "wrong").err();
        assert!(error.is_some_and(|error| error.to_string().contains("refused the user name")));
    }
    Ok(())
}
