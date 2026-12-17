//! The sidecar entry point: the Rust core as a standalone process.
//!
//! The desktop app spawns this binary and talks to it over HTTP on loopback,
//! so the same API serves both the web app and the desktop app.
//!
//! ```text
//! craft-zero-sidecar --port 0 --token <secret> --db <sqlite path>
//! ```
//!
//! `--port 0` asks for a free port; the chosen port is printed on stdout as
//! `LISTENING <port>` so the parent process can read it.
//!
//! This binary does not go through loco's CLI: it drives the boot API directly
//! so its own flags cannot collide with the framework's.

use craft_zero_server::app::App;
use loco_rs::app::Hooks;
use loco_rs::boot::{self, BootResult, ServeParams, StartMode};
use loco_rs::environment::Environment;
use migration::Migrator;
use std::env;
use std::io::Write;
use std::net::TcpListener;

/// The parsed command line.
#[derive(Debug, Default)]
struct Args {
    port: Option<u16>,
    token: Option<String>,
    database: Option<String>,
    binding: Option<String>,
}

/// Parse the sidecar's own flags.
///
/// Everything this binary understands is removed from the argument list, so
/// any remaining flag belongs to the framework.
fn parse_args() -> (Args, Vec<String>) {
    let mut args = Args::default();
    let mut rest: Vec<String> = Vec::new();

    let mut iter = env::args().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--port" => {
                args.port = iter.next().and_then(|value| value.parse().ok());
            }
            "--token" => {
                args.token = iter.next();
            }
            "--db" | "--database" => {
                args.database = iter.next();
            }
            "--binding" => {
                args.binding = iter.next();
            }
            other => {
                rest.push(other.to_owned());
            }
        }
    }

    (args, rest)
}

/// Ask the operating system for a free port.
fn free_port() -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    Ok(listener.local_addr()?.port())
}

/// Generate a random base64 secret for signing tokens.
///
/// Loco expects the secret to be base64 encoded, the same shape
/// `openssl rand -base64 64` produces.
fn generate_secret() -> String {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine as _;

    // 64 random bytes, which is what the documented command produces.
    let mut bytes = [0_u8; 64];
    if getrandom(&mut bytes).is_err() {
        // The randomness is only a fallback for an unusual system; a secret
        // that is not random is still better than a known default.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        bytes[..16].copy_from_slice(&nanos.to_le_bytes());
    }

    STANDARD.encode(bytes)
}

/// Fill a buffer with random bytes.
fn getrandom(buffer: &mut [u8]) -> Result<(), ()> {
    use rand::RngCore;
    rand::rngs::OsRng.try_fill_bytes(buffer).map_err(|_| ())
}

#[tokio::main]
async fn main() -> loco_rs::Result<()> {
    let (args, rest) = parse_args();

    // The sidecar binds loopback only: it must never be reachable from the
    // network.
    let binding = args.binding.unwrap_or_else(|| "127.0.0.1".to_owned());
    env::set_var("BINDING", &binding);

    // Resolve the port before booting, so the parent process learns where the
    // API is.
    let port = match args.port {
        Some(0) | None => free_port().unwrap_or(5150),
        Some(port) => port,
    };
    env::set_var("PORT", port.to_string());

    if let Some(database) = &args.database {
        env::set_var("DATABASE_URL", database.clone());
    }

    if let Some(token) = &args.token {
        // The token is required from clients; the middleware rejects requests
        // that do not present it.
        env::set_var("API_TOKEN", token.clone());
    }

    // The desktop app has no environment to inherit a secret from, so one is
    // generated for this run. It only has to last as long as the process:
    // the tokens it signs are session tokens for this sidecar alone.
    //
    // A deployment that sets JWT_SECRET keeps the secret it set.
    let has_secret = env::var("JWT_SECRET").is_ok_and(|secret| !secret.trim().is_empty());
    if !has_secret {
        env::set_var("JWT_SECRET", generate_secret());
    }

    let environment =
        Environment::from(env::var("LOCO_ENV").unwrap_or_else(|_| "development".to_owned()));
    let config = App::load_config(&environment).await?;

    let boot_result: BootResult =
        boot::create_app::<App, Migrator>(StartMode::ServerOnly, &environment, config).await?;

    // The parent process reads this line to learn where the API is.
    println!("LISTENING {port}");
    let _ = std::io::stdout().flush();

    boot::start::<App>(
        boot_result,
        ServeParams {
            port: i32::from(port),
            binding,
        },
        true,
    )
    .await?;

    // Any leftover flags are a mistake worth reporting.
    if !rest.is_empty() {
        tracing::warn!(?rest, "the sidecar ignored some arguments");
    }

    Ok(())
}
