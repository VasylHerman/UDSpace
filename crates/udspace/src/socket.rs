//! The socket file the `udspace` command and the running UDSpace talk over.

use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use udspace_core::ipc::{self, Answer, Request};

/// The longest line either side reads. Nothing legitimate comes close.
const LONGEST_LINE: u64 = 1 << 20;
/// How long either side waits for the other.
const PATIENCE: Duration = Duration::from_secs(5);
/// How often either end of a stream with nothing to send looks whether the one it serves is
/// still there.
const STILL_THERE_EVERY: Duration = Duration::from_secs(1);

/// A line of a stream, without its line break, and whom to tell once it is written.
pub type Line = (String, Option<Sender<()>>);

/// What UDSpace replies to a command line.
pub enum Reply {
    /// One answer, then the connection ends.
    Answer(Answer),
    /// A successful answer, then every line that arrives here until the sender is dropped or
    /// the reader goes away.
    Stream(Receiver<Line>),
}

/// Why following a stream stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// The connection ended: UDSpace closed it or is gone.
    Ended,
    /// The follower asked to stop.
    Asked,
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
/// each line of the stream to `each`, without its line break. While no line comes,
/// `still_wanted` is asked about once a [`STILL_THERE_EVERY`]. Following stops when the
/// connection ends, or when `each` or `still_wanted` returns `false`. Returns the answer of
/// UDSpace and why following stopped; an answer that is not a success starts no stream.
///
/// # Errors
///
/// Returns a sentence for the user when UDSpace is not running or does not answer.
pub fn follow(
    path: &Path,
    args: Vec<String>,
    mut each: impl FnMut(&str) -> bool,
    mut still_wanted: impl FnMut() -> bool,
) -> Result<(Answer, Stop), String> {
    let stream = connect(path, args)?;
    let mut reader = BufReader::new(&stream);
    let answer = decode(&read_line_from(&mut reader).map_err(|error| no_answer(&error))?)?;
    if answer.exit != ipc::EXIT_OK {
        return Ok((answer, Stop::Ended));
    }
    let stop = read_lines(&stream, &mut reader, &mut each, &mut still_wanted);
    Ok((answer, stop))
}

/// Reads the lines of a stream; see [`follow`].
fn read_lines(
    stream: &UnixStream,
    reader: &mut impl BufRead,
    each: &mut impl FnMut(&str) -> bool,
    still_wanted: &mut impl FnMut() -> bool,
) -> Stop {
    // Changes can be far apart; in between, the follower is asked whether it is still wanted.
    let _ = stream.set_read_timeout(Some(STILL_THERE_EVERY));
    // A line can arrive in parts with a pause between them; what came stays here.
    let mut line = Vec::new();
    loop {
        match reader.read_until(b'\n', &mut line) {
            Ok(_) if line.last() == Some(&b'\n') => {
                line.pop();
                if !each(&String::from_utf8_lossy(&line)) {
                    return Stop::Asked;
                }
                line.clear();
            }
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                if !still_wanted() {
                    return Stop::Asked;
                }
            }
            // The end of the connection, a part of a line before it, or a failure.
            _ => return Stop::Ended,
        }
        if u64::try_from(line.len()).unwrap_or(u64::MAX) > LONGEST_LINE {
            return Stop::Ended;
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
/// `lines` afterwards tells the sender. Who waits for a line is told once it is written.
fn pass_on(mut stream: &UnixStream, lines: &Receiver<Line>) {
    loop {
        match lines.recv_timeout(STILL_THERE_EVERY) {
            Ok((line, written)) => {
                if writeln!(stream, "{line}").is_err() {
                    return;
                }
                if let Some(written) = written {
                    let _ = written.send(());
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
    fn streaming(path: &Path) -> Receiver<SyncSender<Line>> {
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

    fn line(text: &str) -> Line {
        (text.to_owned(), None)
    }

    /// What following returned, and every line it got.
    type Followed = (Result<(Answer, Stop), String>, Vec<String>);

    /// Follows `subscribe` on its own thread, keeping every line, until `wanted` is false.
    fn follower(
        path: &Path,
        wanted: impl FnMut() -> bool + Send + 'static,
    ) -> thread::JoinHandle<Followed> {
        let path = path.to_owned();
        thread::spawn(move || {
            let mut lines = Vec::new();
            let followed = follow(
                &path,
                vec!["subscribe".to_owned()],
                |line| {
                    lines.push(line.to_owned());
                    true
                },
                wanted,
            );
            (followed, lines)
        })
    }

    #[test]
    fn when_a_stream_is_followed_then_every_line_arrives_until_it_ends() {
        let path = socket("follow");
        let sent = streaming(&path);
        let following = follower(&path, || true);
        let to = sent.recv_timeout(PATIENCE).expect("a stream starts");
        let (written, was_written) = mpsc::channel();
        to.send(line("one")).expect("the stream is open");
        to.send(("two".to_owned(), Some(written)))
            .expect("the stream is open");
        // Who waits for a line is told once it is written.
        assert_eq!(was_written.recv_timeout(PATIENCE), Ok(()));
        drop(to);
        let (result, lines) = following.join().expect("the follower ends");
        let (answer, stop) = result.expect("the stream was followed");
        assert_eq!(answer.exit, ipc::EXIT_OK);
        assert_eq!(stop, Stop::Ended);
        assert_eq!(lines, ["one", "two"]);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn when_the_follower_is_no_longer_wanted_then_it_stops_without_waiting_for_a_line() {
        let path = socket("unwanted");
        let sent = streaming(&path);
        let asked = Arc::new(Mutex::new(0));
        let counted = Arc::clone(&asked);
        let started = Instant::now();
        let following = follower(&path, move || {
            let mut asked = counted.lock().expect("the count");
            *asked += 1;
            *asked < 2
        });
        let to = sent.recv_timeout(PATIENCE).expect("a stream starts");
        let (result, lines) = following.join().expect("the follower ends");
        assert_eq!(result.map(|(_, stop)| stop), Ok(Stop::Asked));
        assert_eq!(lines, Vec::<String>::new());
        assert_eq!(*asked.lock().expect("the count"), 2);
        assert!(started.elapsed() < STILL_THERE_EVERY * 4);
        drop(to);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn when_a_line_comes_in_parts_with_a_pause_then_it_arrives_whole() {
        let path = socket("parts");
        let _ = fs::remove_file(&path);
        let listener = UnixListener::bind(&path).expect("the socket can be served");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("a connection");
            let _ = read_line(&stream);
            writeln!(stream, "{}", Answer::ok(String::new()).encode()).expect("the answer");
            write!(stream, "{{\"event\":").expect("a part");
            thread::sleep(STILL_THERE_EVERY + STILL_THERE_EVERY / 2);
            writeln!(stream, "\"mode\"}}").expect("the rest");
        });
        let (followed, lines) = follower(&path, || true).join().expect("the follower ends");
        server.join().expect("the server ends");
        assert_eq!(followed.map(|(_, stop)| stop), Ok(Stop::Ended));
        assert_eq!(lines, [r#"{"event":"mode"}"#]);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn when_the_reply_is_not_a_stream_then_following_returns_the_answer() {
        let path = socket("refused");
        let _sent = streaming(&path);
        let followed = follow(&path, vec!["other".to_owned()], |_| true, || true);
        assert_eq!(followed.map(|(answer, _)| answer.exit), Ok(ipc::EXIT_USAGE));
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
            to.try_send(line("")),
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
        let long = "x".repeat(4096);
        let until = Instant::now() + PATIENCE * 4;
        let mut ended = false;
        while Instant::now() < until {
            if let Err(mpsc::TrySendError::Disconnected(_)) = to.try_send(line(&long)) {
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
