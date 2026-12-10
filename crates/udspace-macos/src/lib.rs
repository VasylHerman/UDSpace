//! The macOS backend of UDSpace.
//!
//! This crate is the only place that talks to macOS. It needs FFI, so `unsafe` is allowed here
//! and every `unsafe` block says why it is sound. On other systems the crate is empty.

#![cfg(target_os = "macos")]
#![allow(unsafe_code)]

pub mod announce;
pub mod app;
pub mod apps;
pub mod away;
pub mod ax;
pub mod classify;
pub mod desk;
pub mod events;
pub mod focus_gate;
pub mod fullscreen_search;
pub mod hotkeys;
pub mod keycodes;
pub mod known;
pub mod login_item;
pub mod manager;
pub mod menu;
pub mod menu_bar;
pub mod on_top;
pub mod orders;
pub mod output;
pub mod panel;
pub mod park_gate;
pub mod parking;
pub mod permission;
pub mod pointer;
pub mod screens;
pub mod worker;
