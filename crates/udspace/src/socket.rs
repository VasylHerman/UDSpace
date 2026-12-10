//! The socket file the `udspace` command and the running UDSpace talk over.

use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use udspace_core::ipc::{self, Answer, Request};

/// The longest line either side reads. Nothing legitimate comes close.
const LONGEST_LINE: u64 = 1 << 20;
/// How long either side waits for the other.
const PATIENCE: Duration = Duration::from_secs(5);
/// How often a stream with nothing to send looks whether its reader is still there.
const STILL_THERE_EVERY: Duration = Duration::from_secs(1);

/// What UDSpace replies to a command line.
pub enum Reply {
    /// One answer, then the connection ends.
    Answer(Answer),
    /// A successful answer, then every line that arrives here until the sender is dropped or
    /// the reader goes away.
    Stream(Receiver<String>),
}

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
    read_line_from(&mut BufReader::new(stream))
}

/// Reads one line of at most [`LONGEST_LINE`] bytes.
fn read_line_from(reader: &mut impl BufRead) -> io::Result<String> {
    let mut line = String::new();
    reader.take(LONGEST_LINE).read_line(&mut line)?;
    Ok(line)
}

fn connect(path: &Path, args: Vec<String>) -> Result<UnixStream, String> {
    let mut stream = UnixStream::connect(path).map_err(|_| {
        "UDSpace is not running. Start it with `open -a UDSpace`, then try again.".to_owned()
    })?;
    stream
        .set_read_timeout(Some(PATIENCE))
        .and_then(|()| stream.set_write_timeout(Some(PATIENCE)))
        .and_then(|()| writeln!(stream, "{}", Request::new(args).encode()))
        .map_err(|error| no_answer(&error))?;
    Ok(stream)
}

fn no_answer(error: &io::Error) -> String {
    format!("UDSpace did not answer: {error}")
}

fn decode(line: &str) -> Result<Answer, String> {
    if line.is_empty() {
        return Err("UDSpace closed the connection without an answer".to_owned());
    }
    Answer::decode(line)
}

/// Sends the words of a command line to the running UDSpace and returns its answer.
///
/// # Errors
///
/// Returns a sentence for the user when UDSpace is not running or does not answer.
pub fn send(path: &Path, args: Vec<String>) -> Result<Answer, String> {
    let stream = connect(path, args)?;
    decode(&read_line(&stream).map_err(|error| no_answer(&error))?)
}

/// Sends the words of a command line that starts a stream, such as `subscribe`, and gives
/// each line of the stream to `each`, without its line break. Returns the answer of UDSpace
/// when the stream ends: when UDSpace ends or closes it, or when `each` fails. An answer that
/// is not a success starts no stream.
///
/// # Errors
///
/// Returns a sentence for the user when UDSpace is not running or does not answer.
pub fn follow(
    path: &Path,
    args: Vec<String>,
    mut each: impl FnMut(&str) -> io::Result<()>,
) -> Result<Answer, String> {
    let stream = connect(path, args)?;
    let mut reader = BufReader::new(&stream);
    let answer = decode(&read_line_from(&mut reader).map_err(|error| no_answer(&error))?)?;
    if answer.exit != ipc::EXIT_OK {
        return Ok(answer);
    }
    // Changes can be far apart.
    let _ = stream.set_read_timeout(None);
    loop {
        match read_line_from(&mut reader) {
            Ok(line) if !line.is_empty() => {
                if each(line.trim_end_matches('\n')).is_err() {
                    return Ok(answer);
                }
            }
            _ => return Ok(answer),
        }
    }
}

/// Starts answering on the socket. `serve` gets the words of each command line, on a thread of
/// its own per connection.
///
/// # Errors
///
/// When the socket file cannot be created.
pub fn serve(
    path: &Path,
    serve: impl Fn(Vec<String>) -> Reply + Send + Sync + Clone + 'static,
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

fn answer(mut stream: &UnixStream, serve: &impl Fn(Vec<String>) -> Reply) {
    let _ = stream.set_read_timeout(Some(PATIENCE));
    let _ = stream.set_write_timeout(Some(PATIENCE));
    let Ok(line) = read_line(stream) else {
        return;
    };
    // A connection that sends nothing only asked whether UDSpace is running.
    if line.trim().is_empty() {
        return;
    }
    let reply = match Request::decode(&line) {
        Ok(request) => serve(request.args),
        Err(answer) => Reply::Answer(answer),
    };
    match reply {
        Reply::Answer(answer) => {
            let _ = writeln!(stream, "{}", answer.encode());
        }
        Reply::Stream(lines) => {
            if writeln!(stream, "{}", Answer::ok(String::new()).encode()).is_ok() {
                pass_on(stream, &lines);
            }
        }
    }
}

/// Writes every line that arrives to the stream, until the sender is dropped or the reader is
/// gone. A reader that does not take a line within [`PATIENCE`] counts as gone. Dropping
/// `lines` afterwards tells the sender.
fn pass_on(mut stream: &UnixStream, lines: &Receiver<String>) {
    loop {
        match lines.recv_timeout(STILL_THERE_EVERY) {
            Ok(line) => {
                if writeln!(stream, "{line}").is_err() {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) if is_gone(stream) => return,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Whether the other side closed the connection. It sends nothing after its request, so an
/// end of input means it is gone.
fn is_gone(mut stream: &UnixStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return true;
    }
    let mut byte = [0];
    let gone = match stream.read(&mut byte) {
        Ok(0) => true,
        Ok(_) => false,
        Err(error) => error.kind() != ErrorKind::WouldBlock,
    };
    gone || stream.set_nonblocking(false).is_err()
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, SyncSender};
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    use super::*;

    /// A socket path of its own for each test.
    fn socket(name: &str) -> PathBuf {
        let path = env::temp_dir().join(format!("udspace-test-{}-{name}.sock", std::process::id()));
        let _ = fs::remove_file(&path);
        path
    }

    /// Serves a stream from the sender this returns to every connection.
    fn streaming(path: &Path) -> Receiver<SyncSender<String>> {
        let (senders, sent) = mpsc::channel();
        let senders = Arc::new(Mutex::new(senders));
        serve(path, move |words| {
            if words.first().is_some_and(|word| word == "subscribe") {
                let (to, from) = mpsc::sync_channel(8);
                let _ = senders.lock().map(|senders| senders.send(to));
                Reply::Stream(from)
            } else {
                Reply::Answer(Answer::usage("no".to_owned()))
            }
        })
        .expect("the socket can be served");
        sent
    }

    #[test]
    fn when_a_stream_is_followed_then_every_line_arrives_until_it_ends() {
        let path = socket("follow");
        let sent = streaming(&path);
        let follower = {
            let path = path.clone();
            thread::spawn(move || {
                let mut lines = Vec::new();
                let answer = follow(&path, vec!["subscribe".to_owned()], |line| {
                    lines.push(line.to_owned());
                    Ok(())
                });
                (answer, lines)
            })
        };
        let to = sent.recv_timeout(PATIENCE).expect("a stream starts");
        to.send("one".to_owned()).expect("the stream is open");
        to.send("two".to_owned()).expect("the stream is open");
        drop(to);
        let (answer, lines) = follower.join().expect("the follower ends");
        assert_eq!(answer.map(|answer| answer.exit), Ok(ipc::EXIT_OK));
        assert_eq!(lines, ["one", "two"]);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn when_the_reply_is_not_a_stream_then_following_returns_the_answer() {
        let path = socket("refused");
        let _sent = streaming(&path);
        let answer = follow(&path, vec!["other".to_owned()], |_| Ok(()));
        assert_eq!(answer.map(|answer| answer.exit), Ok(ipc::EXIT_USAGE));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn when_the_reader_closes_its_end_then_the_sender_learns_it_without_sending() {
        let path = socket("closed");
        let sent = streaming(&path);
        let mut stream = UnixStream::connect(&path).expect("the socket is served");
        writeln!(
            stream,
            "{}",
            Request::new(vec!["subscribe".to_owned()]).encode()
        )
        .expect("the request is sent");
        let to = sent.recv_timeout(PATIENCE).expect("a stream starts");
        drop(stream);
        // Nothing is sent before the stream looks whether its reader is there, so only that
        // look can tell the sender.
        thread::sleep(STILL_THERE_EVERY * 3);
        assert!(matches!(
            to.try_send(String::new()),
            Err(mpsc::TrySendError::Disconnected(_))
        ));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn when_the_reader_stops_reading_then_the_stream_ends_and_the_sender_learns_it() {
        let path = socket("stuck");
        let sent = streaming(&path);
        let mut stream = UnixStream::connect(&path).expect("the socket is served");
        writeln!(
            stream,
            "{}",
            Request::new(vec!["subscribe".to_owned()]).encode()
        )
        .expect("the request is sent");
        let to = sent.recv_timeout(PATIENCE).expect("a stream starts");
        let line = "x".repeat(4096);
        let until = Instant::now() + PATIENCE * 4;
        let mut ended = false;
        while Instant::now() < until {
            if let Err(mpsc::TrySendError::Disconnected(_)) = to.try_send(line.clone()) {
                ended = true;
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
        assert!(ended, "a reader that does not read was not let go");
        drop(stream);
        let _ = fs::remove_file(&path);
    }
}
