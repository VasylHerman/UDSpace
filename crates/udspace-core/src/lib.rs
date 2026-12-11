//! Platform-neutral core of UDSpace.
//!
//! This crate never talks to the operating system. It receives events, updates its own model and
//! returns the effects a platform backend must apply. That keeps every rule of the window manager
//! testable on any machine.

pub mod arrange;
pub mod command;
pub mod config;
pub mod config_path;
pub mod directional;
pub mod engine;
pub mod focus;
pub mod ipc;
pub mod keys;
pub mod layout;
pub mod menu;
pub mod monitors;
pub mod pattern;
pub mod query;
pub mod report;
pub mod rules;
pub mod saved;
pub mod sim;
pub mod tree;
pub mod workspaces;
