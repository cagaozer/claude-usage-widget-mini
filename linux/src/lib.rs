// SPDX-License-Identifier: GPL-3.0-or-later
//! Claude Usage Widget for Linux: shared pieces of the console and desktop faces.
//!
//! Every module is Linux-only. On other targets this crate builds an empty library.

#[cfg(target_os = "linux")]
pub mod desktop;
#[cfg(target_os = "linux")]
pub mod face;
#[cfg(target_os = "linux")]
pub mod paths;
#[cfg(target_os = "linux")]
pub mod secret;
#[cfg(target_os = "linux")]
pub mod store;
#[cfg(target_os = "linux")]
pub mod tui;
