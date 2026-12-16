#![forbid(unsafe_code)]
//! VANTA facade crate.
//!
//! This crate re-exports the active VANTA subsystem crates. Future subsystems
//! are added as separate crates only when real implementations exist.

pub use vanta_app as app;
pub use vanta_browser as browser;
pub use vanta_core as core;
pub use vanta_css as css;
pub use vanta_dom as dom;
pub use vanta_html as html;
pub use vanta_js as js;
pub use vanta_layout as layout;
pub use vanta_loader as loader;
pub use vanta_network as network;
pub use vanta_renderer as renderer;
pub use vanta_security as security;
pub use vanta_storage as storage;
pub use vanta_style as style;
