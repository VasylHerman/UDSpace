//! The macOS backend of UDSpace.
//!
//! This crate is the only place that talks to macOS. It needs FFI, so `unsafe` is allowed here
//! and every `unsafe` block says why it is sound. On other systems the crate is empty.

#![cfg(target_os = "macos")]
#![allow(unsafe_code)]

pub mod app;
pub mod permission;
