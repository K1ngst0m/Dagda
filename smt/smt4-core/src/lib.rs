//! SMT IV series engine shared by the IV and Apocalypse frontends.
pub mod art;
pub mod i18n;
pub mod mods;
pub mod pacing;
pub mod presenter;
pub mod saves;
pub mod scene;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
