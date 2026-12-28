//! The SSH tunnel to the camera, which Sony calls Access Authentication.
//!
//! The camera forwards connections to its own PTP/IP port (Sony's "Camera Control PTP 3
//! Reference", page 40). No command is ever run on it.

use std::{
    borrow::Cow,
    fmt,
    future::ready,
    io::{self, ErrorKind},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{Arc, Mutex, mpsc as blocking},
    thread,
    time::Duration,
};

use russh::{
    Preferred, cipher,
    client::{self, AuthResult, Handle, KeyboardInteractiveAuthResponse as Answer},
    keys::{HashAlg, PublicKeyOrCertificate},
};
use tokio::{
    io::copy,
    runtime::{Builder, Runtime},
    sync::mpsc,
    task::JoinSet,
    time::timeout,
};

use super::{Connection, Identity, PORT};

/// Port of the camera for SSH.
pub const SSH_PORT: u16 = 22;
const PATIENCE: Duration = Duration::from_secs(10);
/// More questions than a camera has reason to ask.
const QUESTIONS: usize = 4;

/// Name and password from the camera's Access Authen. Info.
#[derive(Clone)]
pub struct Login {
    /// User name.
    pub user: String,
    /// Password. Never shown, also not when debugging.
    pub password: String,
}

impl fmt::Debug for Login {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Login").finish_non_exhaustive()
    }
}

/// Asks the camera at `address` for its fingerprint, such as `SHA256:...`, and leaves again.
/// The person compares it with the one that the camera shows.
///
/// # Errors
/// Fails if the camera cannot be reached.
pub fn fingerprint((address, port): (&str, u16)) -> io::Result<String> {
    let guard = Guard::default();
    let found = Arc::clone(&guard.found);
    // The guard trusts nobody, so this always ends with an error.
    let result = runtime()?.block_on(reach(address, port, guard)).map(drop);
    let found = found.lock().map(|found| found.clone()).unwrap_or_default();
    found.ok_or_else(|| result.err().unwrap_or_else(closed))
}

/// Connects to the camera at `address`, a host name or IP address. The password is sent only
/// if the camera proves to have the key with this `fingerprint`.
///
/// # Errors
/// Fails if the camera cannot be reached, is another one, or refuses the login.
pub fn connect(
    (address, port): (&str, u16),
    fingerprint: &str,
    login: Login,
    identity: &Identity,
) -> io::Result<Connection> {
    let address = address.to_owned();
    let guard = Guard {
        trusted: Some(fingerprint.to_owned()),
        ..Guard::default()
    };
    let (requests, asked) = mpsc::unbounded_channel();
    let runtime = runtime()?;
    let (entered, opened) = blocking::channel();
    // Lives as long as the two streams.
    thread::spawn(move || {
        runtime.block_on(async {
            match enter(&address, port, guard, &login).await {
                Ok(camera) => {
                    let _ = entered.send(Ok(()));
                    forward(&camera, asked).await;
                }
                Err(error) => {
                    let _ = entered.send(Err(error));
                }
            }
        });
    });
    opened.recv().map_err(|_| closed())??;
    let open = || {
        let (reply, stream) = blocking::channel();
        requests.send(reply).map_err(|_| closed())?;
        stream.recv().map_err(|_| closed())?
    };
    Connection::open(open()?, open, identity)
}

type Reply = blocking::Sender<io::Result<TcpStream>>;

fn runtime() -> io::Result<Runtime> {
    Builder::new_current_thread().enable_all().build()
}

/// Lets only the camera with the trusted key pass, and remembers which key was found.
#[derive(Default)]
struct Guard {
    trusted: Option<String>,
    found: Arc<Mutex<Option<String>>>,
}

impl client::Handler for Guard {
    type Error = russh::Error;

    fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> impl Future<Output = Result<bool, Self::Error>> {
        // Nobody could check who signed a certificate.
        let found = match key {
            PublicKeyOrCertificate::PublicKey { key, .. } => {
                Some(key.fingerprint(HashAlg::Sha256).to_string())
            }
            PublicKeyOrCertificate::Certificate(_) => None,
        };
        let trusted = found.is_some() && found == self.trusted;
        if let Ok(mut place) = self.found.lock() {
            *place = found;
        }
        ready(Ok(trusted))
    }
}

/// Reaches the camera, checks that it is the right one, and logs in.
async fn enter(address: &str, port: u16, guard: Guard, login: &Login) -> io::Result<Handle<Guard>> {
    let mut camera = reach(address, port, guard).await?;
    let entered = timeout(PATIENCE, authenticate(&mut camera, login));
    if entered.await.map_err(|_| silent())?? {
        return Ok(camera);
    }
    Err(io::Error::new(
        ErrorKind::PermissionDenied,
        "the camera refused the user name or password; see its Access Authen. Info",
    ))
}

async fn reach(address: &str, port: u16, guard: Guard) -> io::Result<Handle<Guard>> {
    let mut config = client::Config::default();
    config.preferred = Preferred {
        cipher: Cow::Borrowed(&[cipher::AES_128_CTR]),
        ..Preferred::DEFAULT
    };
    config.keepalive_interval = Some(PATIENCE);
    config.nodelay = true;
    let stream = timeout(PATIENCE, tokio::net::TcpStream::connect((address, port)));
    let stream = stream.await.map_err(|_| silent())??;
    let camera = client::connect_stream(Arc::new(config), stream, guard);
    let camera = timeout(PATIENCE, camera).await.map_err(|_| silent())?;
    camera.map_err(|error| match error {
        russh::Error::UnknownKey => io::Error::new(
            ErrorKind::PermissionDenied,
            "this is not the trusted camera: its fingerprint differs. No password was sent",
        ),
        error => io::Error::other(error),
    })
}

/// Answers the camera's questions with the password, or sends it directly if it prefers that.
async fn authenticate(camera: &mut Handle<Guard>, login: &Login) -> io::Result<bool> {
    let user = login.user.as_str();
    let mut answer = camera
        .authenticate_keyboard_interactive_start(user, None)
        .await
        .map_err(io::Error::other)?;
    for _ in 0..QUESTIONS {
        let Answer::InfoRequest { prompts, .. } = answer else {
            break;
        };
        // Only a hidden question is about the password.
        let respond = prompts.iter().map(|prompt| {
            if prompt.echo {
                login.user.clone()
            } else {
                login.password.clone()
            }
        });
        answer = camera
            .authenticate_keyboard_interactive_respond(respond.collect())
            .await
            .map_err(io::Error::other)?;
    }
    match answer {
        Answer::Success => Ok(true),
        Answer::InfoRequest { .. } => Ok(false),
        Answer::Failure {
            remaining_methods, ..
        } => {
            if !remaining_methods.contains(&russh::MethodKind::Password) {
                return Ok(false);
            }
            let password = login.password.as_str();
            let result = camera.authenticate_password(user, password).await;
            Ok(matches!(
                result.map_err(io::Error::other)?,
                AuthResult::Success
            ))
        }
    }
}

/// Opens a stream to the camera's PTP/IP port for each request, until all are closed.
async fn forward(camera: &Handle<Guard>, mut requests: mpsc::UnboundedReceiver<Reply>) {
    let mut streams = JoinSet::new();
    while let Some(reply) = requests.recv().await {
        let _ = reply.send(open(camera, &mut streams).await);
    }
    while streams.join_next().await.is_some() {}
    let _ = camera
        .disconnect(russh::Disconnect::ByApplication, "", "")
        .await;
}

async fn open(camera: &Handle<Guard>, streams: &mut JoinSet<()>) -> io::Result<TcpStream> {
    let channel = camera.channel_open_direct_tcpip("localhost", PORT.into(), "127.0.0.1", 0);
    let channel = timeout(PATIENCE, channel).await.map_err(|_| silent())?;
    let (mut from_camera, mut to_camera) =
        tokio::io::split(channel.map_err(io::Error::other)?.into_stream());
    let (ours, theirs) = pair()?;
    theirs.set_nonblocking(true)?;
    let mut theirs = tokio::net::TcpStream::from_std(theirs)?;
    streams.spawn(async move {
        let (mut from_us, mut to_us) = theirs.split();
        tokio::select! {
            _ = copy(&mut from_us, &mut to_camera) => {}
            _ = copy(&mut from_camera, &mut to_us) => {}
        }
    });
    Ok(ours)
}

/// Two ends of a connection inside this computer. No other program can take the second one.
fn pair() -> io::Result<(TcpStream, TcpStream)> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let ours = TcpStream::connect(listener.local_addr()?)?;
    let own = ours.local_addr()?;
    loop {
        let (theirs, from) = listener.accept()?;
        if from == own {
            return Ok((ours, theirs));
        }
    }
}

fn silent() -> io::Error {
    io::Error::new(ErrorKind::TimedOut, "the camera does not answer")
}

fn closed() -> io::Error {
    io::Error::new(ErrorKind::ConnectionAborted, "the connection was closed")
}

#[cfg(test)]
mod tests;
