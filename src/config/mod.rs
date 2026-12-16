//! Configuration: schema, TOML storage, validation and migration.

mod migrate;
mod schema;
mod store;
mod value;

pub use migrate::VERSION;
pub use schema::*;
pub use store::{Issue, Loaded, Store, export, parse, render};
pub use value::{Auto, Control, Rgb, Setting, Value};
