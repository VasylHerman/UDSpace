//! The Linux backend of UDSpace: the side of the UDSpace process that serves the GNOME Shell
//! extension.
//!
//! On Wayland only the shell can move the windows of other applications, so a shell extension
//! reports what happens and carries out what the core decides. It connects to a Unix socket
//! that this crate listens on and speaks the line protocol of [`protocol`].
//!
//! - [`protocol`] holds every message, for this crate and for tests that stand in for the
//!   extension.
//! - [`session`] turns messages into core events and core effects into messages. It does no
//!   I/O, so a recorded session can be replayed against it.
//! - [`server`] owns the sockets and the one thread that owns the state.
//! - [`login`] starts UDSpace with the graphical session, as a systemd user service.

pub mod login;
pub mod protocol;
pub mod server;
pub mod session;
pub mod translate;
