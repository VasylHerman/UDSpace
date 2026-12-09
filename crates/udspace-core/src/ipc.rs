//! What the `udspace` command and the running UDSpace say to each other.
//!
//! They talk over a socket file that belongs to one user. The command sends one line, a
//! [`Request`]; UDSpace answers with one line, an [`Answer`]. Both lines are JSON and both carry
//! the version of this protocol, so that an old command and a new UDSpace notice each other.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// The version of the protocol this build speaks.
pub const VERSION: u32 = 1;

/// Exit code of a command that did what it was asked.
pub const EXIT_OK: i32 = 0;
/// Exit code of a command that was understood but changed nothing.
pub const EXIT_FAILED: i32 = 1;
/// Exit code of a command that was not understood, or could not reach UDSpace.
pub const EXIT_USAGE: i32 = 2;

/// Where the socket file is.
///
/// `runtime_dir` is the value of `XDG_RUNTIME_DIR`, the directory a system gives each user for
/// such files. Without it the file is in `/tmp` and named after the user's numeric identifier.
#[must_use]
pub fn socket_path(runtime_dir: Option<&str>, user_id: u32) -> PathBuf {
    match runtime_dir.map(PathBuf::from) {
        Some(dir) if dir.is_absolute() => dir.join("udspace.sock"),
        _ => PathBuf::from(format!("/tmp/udspace-{user_id}.sock")),
    }
}

/// What the command sends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    /// The protocol version of the sender.
    pub version: u32,
    /// The words after `udspace` on the command line.
    pub args: Vec<String>,
}

/// What UDSpace answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    /// The protocol version of the sender.
    pub version: u32,
    /// The exit code the command should end with.
    pub exit: i32,
    /// Text for standard output.
    pub stdout: String,
    /// Text for standard error.
    pub stderr: String,
}

impl Request {
    /// A request of this build's protocol version.
    #[must_use]
    pub fn new(args: Vec<String>) -> Self {
        Self {
            version: VERSION,
            args,
        }
    }

    /// The request as one line, without the line break.
    #[must_use]
    pub fn encode(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Reads a request from one line.
    ///
    /// # Errors
    ///
    /// Returns an answer to send back when the line is not a request, or is of another version.
    pub fn decode(line: &str) -> Result<Self, Answer> {
        let request: Self = serde_json::from_str(line.trim())
            .map_err(|error| Answer::usage(format!("cannot read the request: {error}")))?;
        if request.version != VERSION {
            return Err(Answer::usage(format!(
                "the udspace command speaks protocol version {}, but the running UDSpace speaks \
                 version {VERSION}; restart UDSpace so that both are the same release",
                request.version
            )));
        }
        Ok(request)
    }
}

impl Answer {
    /// The command did what it was asked; `stdout` is what it printed.
    #[must_use]
    pub fn ok(stdout: String) -> Self {
        Self {
            version: VERSION,
            exit: EXIT_OK,
            stdout,
            stderr: String::new(),
        }
    }

    /// The command was understood but changed nothing.
    #[must_use]
    pub fn failed(stderr: String) -> Self {
        Self {
            version: VERSION,
            exit: EXIT_FAILED,
            stdout: String::new(),
            stderr,
        }
    }

    /// The command was not understood.
    #[must_use]
    pub fn usage(stderr: String) -> Self {
        Self {
            version: VERSION,
            exit: EXIT_USAGE,
            stdout: String::new(),
            stderr,
        }
    }

    /// The answer as one line, without the line break.
    #[must_use]
    pub fn encode(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Reads an answer from one line.
    ///
    /// # Errors
    ///
    /// Returns a sentence for the user when the line is not an answer.
    pub fn decode(line: &str) -> Result<Self, String> {
        serde_json::from_str(line.trim())
            .map_err(|error| format!("cannot read the answer of UDSpace: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_the_system_gives_a_runtime_directory_then_the_socket_is_there() {
        assert_eq!(
            socket_path(Some("/run/user/1000"), 1000),
            PathBuf::from("/run/user/1000/udspace.sock")
        );
    }

    #[test]
    fn when_there_is_no_runtime_directory_then_the_socket_is_named_after_the_user() {
        assert_eq!(
            socket_path(None, 501),
            PathBuf::from("/tmp/udspace-501.sock")
        );
        assert_eq!(
            socket_path(Some("relative"), 501),
            PathBuf::from("/tmp/udspace-501.sock")
        );
    }

    #[test]
    fn when_a_request_is_sent_then_it_arrives_unchanged() {
        let request = Request::new(vec!["workspace".to_owned(), "a \"b\"\n".to_owned()]);
        let line = request.encode();
        assert!(!line.contains('\n'));
        assert_eq!(Request::decode(&line), Ok(request));
    }

    #[test]
    fn when_an_answer_is_sent_then_it_arrives_unchanged() {
        let answer = Answer::failed("focus left: there is no window in that direction".to_owned());
        assert_eq!(Answer::decode(&answer.encode()), Ok(answer));
    }

    #[test]
    fn when_the_command_is_of_another_release_then_the_answer_says_to_restart() {
        let answer = Request::decode(r#"{"version":7,"args":[]}"#).unwrap_err();
        assert_eq!(answer.exit, EXIT_USAGE);
        assert!(answer.stderr.contains("version 7"), "{}", answer.stderr);
        assert!(
            answer.stderr.contains("restart UDSpace"),
            "{}",
            answer.stderr
        );
    }

    #[test]
    fn when_the_line_is_not_a_request_then_the_answer_is_a_usage_error() {
        assert_eq!(Request::decode("hello").unwrap_err().exit, EXIT_USAGE);
    }
}
