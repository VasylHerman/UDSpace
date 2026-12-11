//! The socket of the extension and the thread that owns the state.
//!
//! One thread, the one that calls [`run`], owns the [`Session`] and with it all the state of
//! the window manager. Everything else reaches it through one channel of [`Input`]s: the
//! lines of the extension, the commands of the command line and changes of the config file.
//! Each connection has a thread that reads its lines and a thread that writes them, so the
//! owner never waits for the extension.

use std::collections::BTreeMap;
use std::fs::{self, DirBuilder};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use udspace_core::ipc::Answer;

use crate::protocol::LONGEST_LINE;
use crate::session::{Connection, Output, Session};

/// How long the writer of a connection waits for the extension to take a line. An extension
/// that takes longer is stuck, and its connection is ended.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long a new connection may take to send its first line. One that sends nothing in time
/// is ended, so silent connections do not pile up. A watcher of the connection ends it by
/// shutting the socket down: a read timeout of the socket was seen not to fire on macOS.
const HELLO_WITHIN: Duration = Duration::from_secs(5);
/// How often the acceptor looks whether it must stop while no connection arrives.
const LOOK_EVERY: Duration = Duration::from_millis(50);
/// How long the acceptor pauses after accepting failed, as when the process is out of file
/// descriptors, so that it does not spin.
const AFTER_FAILURE: Duration = Duration::from_millis(250);

/// Something for the thread that owns the state.
pub enum Input {
    /// A connection to the socket of the extension opened. Lines for it go to `writer`; `None`
    /// ends it.
    Opened {
        /// The connection.
        connection: Connection,
        /// Where its lines go.
        writer: Sender<Option<String>>,
    },
    /// A line arrived on a connection, without its line break.
    Line(Connection, String),
    /// A connection ended.
    Closed(Connection),
    /// The words of a command line; the answer goes to `reply`.
    Command {
        /// The words after `udspace`.
        words: Vec<String>,
        /// Where the answer goes.
        reply: Sender<Answer>,
    },
    /// The config file changed.
    ConfigFileChanged,
    /// Stop: [`run`] returns.
    Stop,
}

/// Runs the session until [`Input::Stop`] arrives, the session asks to stop or every sender is
/// gone, and returns it. Connections still open are ended.
///
/// The layout is written down a moment after it changes, at once when the extension goes
/// away, as when the session of the user ends, and when this returns.
#[must_use]
pub fn run(mut session: Session, inputs: &Receiver<Input>) -> Session {
    let mut writers: BTreeMap<Connection, Sender<Option<String>>> = BTreeMap::new();
    let mut stop = false;
    let mut save_at: Option<Instant> = None;
    loop {
        let input = match save_at {
            Some(at) => match inputs.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(input) => Some(input),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match inputs.recv() {
                Ok(input) => Some(input),
                Err(_) => break,
            },
        };
        let was_ready = session.is_ready();
        let outputs = match input {
            None => Vec::new(),
            Some(input) => match input {
                Input::Opened { connection, writer } => {
                    writers.insert(connection, writer);
                    Vec::new()
                }
                Input::Line(connection, line) => session.line(connection, &line),
                Input::Closed(connection) => {
                    writers.remove(&connection);
                    session.closed(connection)
                }
                Input::Command { words, reply } => {
                    let (answer, outputs) = session.command(&words);
                    let _ = reply.send(answer);
                    outputs
                }
                Input::ConfigFileChanged => session.config_file_changed(),
                Input::Stop => break,
            },
        };
        for output in outputs {
            match output {
                Output::Send(connection, message) => {
                    if let Some(writer) = writers.get(&connection) {
                        let _ = writer.send(Some(message.encode()));
                    }
                }
                Output::Close(connection) => {
                    if let Some(writer) = writers.remove(&connection) {
                        let _ = writer.send(None);
                    }
                }
                Output::Stop => stop = true,
            }
        }
        if stop {
            break;
        }
        let gone = was_ready && !session.is_ready();
        save_at = session.keep_layout(Instant::now(), gone);
    }
    session.keep_layout(Instant::now(), true);
    for writer in writers.into_values() {
        let _ = writer.send(None);
    }
    session
}

/// The socket of the extension, being listened on.
pub struct Listening {
    path: PathBuf,
    stop: Arc<AtomicBool>,
    acceptor: Option<JoinHandle<()>>,
}

/// Listens on the socket of the extension at `path` and sends what happens on it to
/// `inputs`. The directory of the socket is made for this user alone, and so is the socket.
///
/// # Errors
///
/// When another UDSpace listens on the socket already, or the socket cannot be made.
pub fn listen(path: &Path, inputs: Sender<Input>) -> io::Result<Listening> {
    listen_within(path, inputs, HELLO_WITHIN)
}

/// [`listen`], with the time a new connection has for its first line.
fn listen_within(
    path: &Path,
    inputs: Sender<Input>,
    hello_within: Duration,
) -> io::Result<Listening> {
    if let Some(dir) = path.parent() {
        DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        // A directory that was there already keeps the mode it had, as one made by an older
        // UDSpace or another program: the mode is set whether it was made here or not.
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    if UnixStream::connect(path).is_ok() {
        return Err(io::Error::new(
            ErrorKind::AddrInUse,
            "another UDSpace serves the extension already",
        ));
    }
    // A file left by a UDSpace that ended would make binding fail.
    let _ = fs::remove_file(path);
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    // The acceptor never blocks, so it can stop without anything connecting to it.
    listener.set_nonblocking(true)?;
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    let acceptor = thread::Builder::new()
        .name("shell-socket".to_owned())
        .spawn(move || accept(&listener, &inputs, &stopped, hello_within))?;
    Ok(Listening {
        path: path.to_owned(),
        stop,
        acceptor: Some(acceptor),
    })
}

impl Listening {
    /// Where the socket is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Stops listening and removes the socket. Connections that are open stay open until
    /// [`run`] ends them.
    pub fn stop(mut self) {
        self.end();
    }

    fn end(&mut self) {
        // The acceptor looks at this every [`LOOK_EVERY`], whether the socket file is there
        // or not.
        self.stop.store(true, Ordering::SeqCst);
        if let Some(acceptor) = self.acceptor.take() {
            let _ = acceptor.join();
        }
        let _ = fs::remove_file(&self.path);
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        if self.acceptor.is_some() {
            self.end();
        }
    }
}

fn accept(
    listener: &UnixListener,
    inputs: &Sender<Input>,
    stop: &AtomicBool,
    hello_within: Duration,
) {
    let mut next: Connection = 0;
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                // On some systems a connection takes over the mode of the listener.
                if stream.set_nonblocking(false).is_err() {
                    continue;
                }
                next += 1;
                if open(stream, next, inputs, hello_within).is_err() {
                    // The owner of the state is gone.
                    return;
                }
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => thread::sleep(LOOK_EVERY),
            Err(_) => thread::sleep(AFTER_FAILURE),
        }
    }
}

/// Starts the reader and the writer of a new connection.
fn open(
    stream: UnixStream,
    connection: Connection,
    inputs: &Sender<Input>,
    hello_within: Duration,
) -> Result<(), ()> {
    let (writer, lines) = mpsc::channel();
    inputs
        .send(Input::Opened { connection, writer })
        .map_err(|_| ())?;
    let Ok(reading) = stream.try_clone() else {
        let _ = inputs.send(Input::Closed(connection));
        return Ok(());
    };
    let Ok(watched) = stream.try_clone() else {
        let _ = inputs.send(Input::Closed(connection));
        return Ok(());
    };
    let _ = stream.set_write_timeout(Some(PATIENCE));
    let to_owner = inputs.clone();
    let (first_line, waiting) = mpsc::channel();
    let started = thread::Builder::new()
        .name("shell-hello".to_owned())
        .spawn(move || end_unless_hello(&watched, &waiting, hello_within))
        .and_then(|_| {
            thread::Builder::new()
                .name("shell-reader".to_owned())
                .spawn(move || read(&reading, connection, &to_owner, &first_line))
        })
        .and_then(|_| {
            thread::Builder::new()
                .name("shell-writer".to_owned())
                .spawn(move || write(&stream, &lines))
        });
    if started.is_err() {
        let _ = inputs.send(Input::Closed(connection));
    }
    Ok(())
}

/// Ends a connection by shutting its socket down, which also ends a read that waits, unless
/// its first line arrives within `hello_within`. Returns when the line arrived, the reader
/// ended, or the connection was ended.
fn end_unless_hello(stream: &UnixStream, first_line: &Receiver<()>, hello_within: Duration) {
    if let Err(RecvTimeoutError::Timeout) = first_line.recv_timeout(hello_within) {
        let _ = stream.shutdown(Shutdown::Both);
    }
}

/// Passes every line of a connection on, until it ends or sends a line that is too long. The
/// first line is also told to `first_line`.
fn read(
    stream: &UnixStream,
    connection: Connection,
    inputs: &Sender<Input>,
    first_line: &Sender<()>,
) {
    let mut first = true;
    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    loop {
        line.clear();
        let limit = u64::try_from(LONGEST_LINE + 1).unwrap_or(u64::MAX);
        match (&mut reader).take(limit).read_until(b'\n', &mut line) {
            Ok(_) if line.last() == Some(&b'\n') => {
                line.pop();
                // After the first line the extension may stay quiet as long as it likes.
                if first {
                    first = false;
                    let _ = first_line.send(());
                }
                let text = String::from_utf8_lossy(&line).into_owned();
                if inputs.send(Input::Line(connection, text)).is_err() {
                    break;
                }
            }
            // The end, a part of a line before it, a line that is too long, or a failure.
            _ => break,
        }
    }
    let _ = stream.shutdown(Shutdown::Both);
    let _ = inputs.send(Input::Closed(connection));
}

/// Writes every line that arrives, until `None` arrives, the owner is gone, or the extension
/// does not take a line in time. The connection is ended then.
fn write(mut stream: &UnixStream, lines: &Receiver<Option<String>>) {
    while let Ok(Some(line)) = lines.recv() {
        if writeln!(stream, "{line}").is_err() {
            break;
        }
    }
    let _ = stream.shutdown(Shutdown::Both);
}

#[cfg(test)]
mod tests {
    use std::env;

    use super::*;

    fn socket(name: &str) -> PathBuf {
        env::temp_dir()
            .join(format!("udspace-linux-{}-{name}", std::process::id()))
            .join("shell.sock")
    }

    #[test]
    fn when_udspace_listens_then_the_socket_is_for_this_user_alone() {
        let path = socket("mode");
        let (inputs, _received) = mpsc::channel();
        let listening = listen(&path, inputs).expect("listening");
        let mode = |path: &Path| {
            fs::metadata(path)
                .expect("the file exists")
                .permissions()
                .mode()
                & 0o777
        };
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().expect("a directory")), 0o700);
        listening.stop();
        assert!(!path.exists());
    }

    #[test]
    fn when_the_directory_of_the_socket_is_open_to_others_then_it_is_closed_to_them() {
        let path = socket("open-directory");
        let dir = path.parent().expect("a directory");
        fs::create_dir_all(dir).expect("made");
        fs::set_permissions(dir, fs::Permissions::from_mode(0o775)).expect("opened");
        let (inputs, _received) = mpsc::channel();
        let listening = listen(&path, inputs).expect("listening");
        let mode = fs::metadata(dir).expect("there").permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        listening.stop();
    }

    #[test]
    fn when_another_udspace_listens_then_listening_again_fails() {
        let path = socket("twice");
        let (inputs, _received) = mpsc::channel();
        let first = listen(&path, inputs.clone()).expect("listening");
        let second = listen(&path, inputs);
        assert_eq!(
            second.err().map(|error| error.kind()),
            Some(ErrorKind::AddrInUse)
        );
        drop(first);
    }

    /// Waits for the end of a connection, leaving out other inputs.
    fn wait_for_closed(received: &Receiver<Input>, within: Duration) -> bool {
        let until = std::time::Instant::now() + within;
        while let Some(left) = until.checked_duration_since(std::time::Instant::now()) {
            match received.recv_timeout(left) {
                Ok(Input::Closed(_)) => return true,
                Ok(Input::Line(..)) => panic!("no line was sent"),
                Ok(_) => {}
                Err(_) => return false,
            }
        }
        false
    }

    #[test]
    fn when_a_connection_sends_no_first_line_in_time_then_it_is_ended() {
        let path = socket("silent");
        let (inputs, received) = mpsc::channel();
        // No time at all for the first line: the connection is ended whenever it is accepted,
        // whatever the timing of the threads.
        let _listening = listen_within(&path, inputs, Duration::ZERO).expect("listening");
        let mut stream = UnixStream::connect(&path).expect("connected");
        assert!(wait_for_closed(&received, PATIENCE));
        let mut rest = Vec::new();
        assert_eq!(stream.read_to_end(&mut rest).ok(), Some(0));
    }

    #[test]
    fn when_the_socket_file_is_gone_then_listening_still_stops() {
        let path = socket("gone");
        let (inputs, _received) = mpsc::channel();
        let listening = listen(&path, inputs).expect("listening");
        fs::remove_file(&path).expect("the file was there");
        let (stopped, has_stopped) = mpsc::channel();
        thread::spawn(move || {
            listening.stop();
            let _ = stopped.send(());
        });
        assert_eq!(has_stopped.recv_timeout(PATIENCE), Ok(()));
    }

    #[test]
    fn when_a_line_is_too_long_then_the_connection_ends() {
        let path = socket("long");
        let (inputs, received) = mpsc::channel();
        let _listening = listen(&path, inputs).expect("listening");
        let mut stream = UnixStream::connect(&path).expect("connected");
        let long = vec![b'x'; LONGEST_LINE + 2];
        // The reader may end the connection before all of it is written.
        let _ = stream.write_all(&long);
        let mut ended = false;
        while let Ok(input) = received.recv_timeout(PATIENCE) {
            match input {
                Input::Line(..) => panic!("a line that is too long arrived"),
                Input::Closed(_) => {
                    ended = true;
                    break;
                }
                _ => {}
            }
        }
        assert!(ended);
        let mut rest = Vec::new();
        assert_eq!(stream.read_to_end(&mut rest).ok(), Some(0));
    }
}
