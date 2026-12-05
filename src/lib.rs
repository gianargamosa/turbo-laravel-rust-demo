pub mod agents;
mod app;
pub mod channels;
pub mod config;
mod console;
pub mod events;
pub mod http;
pub mod i18n;
pub mod icons;
pub mod knowledge;
pub mod listeners;
pub mod logos;
pub mod markdown;
pub mod models;
pub mod routes;
#[path = "../database/seeders/mod.rs"]
pub mod seeders;
pub mod services;
pub mod social;
pub mod testing;
pub mod views;

pub use app::{configure, create};

rust_i18n::i18n!("locales", fallback = "en");
