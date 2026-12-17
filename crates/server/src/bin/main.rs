//! The main entry point: `cargo run -p craft-zero-server`.
//!
//! This is the standard loco CLI, used for local development and for the
//! deployed web service.

use craft_zero_server::app::App;
use loco_rs::cli;
use migration::Migrator;

#[tokio::main]
async fn main() -> loco_rs::Result<()> {
    cli::main::<App, Migrator>().await
}
