//! The socket file the `udspace` command and the running UDSpace talk over.

use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use udspace_core::ipc::{self, Answer, Request};

/// The longest line either side reads. Nothing legitimate comes close.
const LONGEST_LINE: u64 = 1 << 20;
/// How long either side waits for the other.
const PATIENCE: Duration = Duration::from_secs(5);

/// Where the socket file of the current user is.
pub fn path() -> PathBuf {
    let runtime_dir = env::var("XDG_RUNTIME_DIR").ok();
    // The owner of the home directory is the user; this needs no call outside the standard
    // library.
    let user_id = env::var("HOME")
        .ok()
        .and_then(|home| fs::metadata(home).ok())
        .map_or(0, |home| home.uid());
    ipc::socket_path(runtime_dir.as_deref(), user_id)
}

/// Whether a UDSpace is running and answering on this socket.
pub fn is_served(path: &Path) -> bool {
    UnixStream::connect(path).is_ok()
}

fn read_line(stream: &UnixStream) -> io::Result<String> {
    let mut line = String::new();
    BufReader::new(stream.take(LONGEST_LINE)).read_line(&mut line)?;
    Ok(line)
}

/// Sends the words of a command line to the running UDSpace and returns its answer.
///
/// # Errors
///
/// Returns a sentence for the user when UDSpace is not running or does not answer.
pub fn send(path: &Path, args: Vec<String>) -> Result<Answer, String> {
    let mut stream = UnixStream::connect(path).map_err(|_| {
        "UDSpace is not running. Start it with `open -a UDSpace`, then try again.".to_owned()
    })?;
    let no_answer = |error: io::Error| format!("UDSpace did not answer: {error}");
    stream
        .set_read_timeout(Some(PATIENCE))
        .and_then(|()| stream.set_write_timeout(Some(PATIENCE)))
        .map_err(no_answer)?;
    writeln!(stream, "{}", Request::new(args).encode()).map_err(no_answer)?;
    let line = read_line(&stream).map_err(no_answer)?;
    if line.is_empty() {
        return Err("UDSpace closed the connection without an answer".to_owned());
    }
    Answer::decode(&line)
}

/// Starts answering on the socket. `serve` gets the words of each command line, on a thread of
/// its own per connection.
///
/// # Errors
///
/// When the socket file cannot be created.
pub fn serve(
    path: &Path,
    serve: impl Fn(Vec<String>) -> Answer + Send + Sync + Clone + 'static,
) -> io::Result<()> {
    // A file left by a UDSpace that is gone would make binding fail.
    let _ = fs::remove_file(path);
    let listener = UnixListener::bind(path)?;
    // Only this user may send commands.
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    thread::Builder::new()
        .name("socket".to_owned())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let serve = serve.clone();
                let _ = thread::Builder::new()
                    .name("socket-client".to_owned())
                    .spawn(move || answer(&stream, &serve));
            }
        })?;
    Ok(())
}

fn answer(mut stream: &UnixStream, serve: &impl Fn(Vec<String>) -> Answer) {
    let _ = stream.set_read_timeout(Some(PATIENCE));
    let _ = stream.set_write_timeout(Some(PATIENCE));
    let Ok(line) = read_line(stream) else {
        return;
    };
    // A connection that sends nothing only asked whether UDSpace is running.
    if line.trim().is_empty() {
        return;
    }
    let answer = match Request::decode(&line) {
        Ok(request) => serve(request.args),
        Err(answer) => answer,
    };
    let _ = writeln!(stream, "{}", answer.encode());
}
