//! The executable. Everything is in the library, so tests can reach it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    std::process::exit(spark_mediaflyout::app::cli::main());
}
