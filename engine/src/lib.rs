// camelCase and explicit returns are this project's style in every language
#![allow(non_snake_case, clippy::needless_return)]

pub mod css;
pub mod addons;
pub mod dom;
pub mod flow;
pub mod layout;
pub mod market;
pub mod script;
pub mod selector;
pub mod style;
pub mod theme;
pub mod value;

// the release this is, which the app compares with the newest one
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub use script::{Button, Engine, Entry, Extension, Extra, Library, Picture, Player, Pointer, Request, Song, Warp};
pub use theme::{Rgb, Theme};
