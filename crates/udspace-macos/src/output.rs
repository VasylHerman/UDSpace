//! Whether the program that reads the output of `udspace` is still there.

use std::os::fd::{AsFd, AsRawFd};

/// Whether the reading end of `output` is closed, such as a pipe into `head` that has read
/// what it wanted. A terminal or a file is never closed this way. Does not wait.
#[must_use]
pub fn is_closed(output: &impl AsFd) -> bool {
    let mut poll = libc::pollfd {
        fd: output.as_fd().as_raw_fd(),
        events: libc::POLLOUT,
        revents: 0,
    };
    // SAFETY: `poll` points to one valid `pollfd` that lives for the call, the count is 1 and
    // the timeout of 0 makes the call return at once. The descriptor is borrowed, so it stays
    // open during the call.
    let ready = unsafe { libc::poll(&raw mut poll, 1, 0) };
    ready > 0 && poll.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;

    #[test]
    fn when_the_reader_of_a_pipe_is_there_then_the_output_is_open() {
        let (reader, writer) = io::pipe().expect("a pipe");
        assert!(!is_closed(&writer));
        drop(reader);
    }

    #[test]
    fn when_the_reader_of_a_pipe_closes_it_then_the_output_is_closed() {
        let (reader, writer) = io::pipe().expect("a pipe");
        drop(reader);
        assert!(is_closed(&writer));
    }
}
