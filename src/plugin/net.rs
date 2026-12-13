//! Letting a plugin reach the network, and nothing else.
//!
//! A plugin runs as a WebAssembly module, and `wasmtime` gives it no network at all: a
//! plugin that opens a socket is told the platform does not support it. So the only way for
//! a plugin to reach the network is to ask the host, and the host is the one that decides.
//!
//! That makes the host a proxy, and a proxy is only as good as the rule behind it. The rule
//! is the same rule every other permission follows: the manifest names the hosts the plugin
//! may reach, and the host checks the request against that list before it goes out. A host
//! that is not named is not reached, and neither is a request that tries to slip past by
//! naming the host in a different way.
//!
//! Two things are worth saying plainly. First, the host sees every request the plugin makes,
//! so a plugin that asks to reach a host can learn what is on it. Second, the rule is by
//! host, not by path or by address: a plugin allowed to reach `api.github.com` can reach
//! any address that host answers for, including one that redirects elsewhere.

use std::net::IpAddr;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::PluginManifest;

/// The method a plugin sends to reach the network.
pub const METHOD: &str = "craft-zero/http";

/// How long a request may take.
const TIMEOUT: Duration = Duration::from_secs(20);

/// How large an answer may be. A plugin that asks for a file it cannot use is refused
/// rather than filling the memory of the host.
const MAX_BYTES: usize = 8 * 1024 * 1024;
/// What a plugin asks the host to fetch.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "method", rename_all = "lowercase")]
pub enum Ask {
    /// Fetch a page.
    Get {
        /// The address to fetch.
        url: String,
        /// Headers to send, as name and value.
        #[serde(default)]
        headers: Vec<Header>,
    },
    /// Fetch a page and post to it.
    Post {
        /// The address to fetch.
        url: String,
        /// The body to send.
        #[serde(default)]
        body: String,
        /// Headers to send, as name and value.
        #[serde(default)]
        headers: Vec<Header>,
    },
}

/// A header to send.
#[derive(Debug, Clone, Deserialize)]
pub struct Header {
    /// The header's name.
    pub name: String,
    /// Its value.
    pub value: String,
}

/// What the host fetched.
#[derive(Debug, Clone, Serialize)]
pub struct Answer {
    /// What happened, in words a person can read.
    pub message: String,
    /// The status the server answered with.
    pub status: u16,
    /// The body, as text.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub body: String,
}

/// Fetches a page for a plugin, if the plugin's manifest allows the host.
///
/// The check comes first: a plugin that named no host is refused before anything is sent.
/// The host is read from the address itself, so a plugin cannot claim one host and reach
/// another.
pub fn fetch(manifest: &PluginManifest, params: &serde_json::Value) -> Result<Answer, String> {
    let Ok(ask) = serde_json::from_value::<Ask>(params.clone()) else {
        return Err("this request does not say what it wants".to_string());
    };
    let (url, body, headers) = match ask {
        Ask::Get { url, headers } => (url, None, headers),
        Ask::Post { url, body, headers } => (url, Some(body), headers),
    };
    let host = host_of(&url)?;
    // The gate: the host the plugin named, checked against the one it asked for.
    if !manifest.reaches(&host) {
        return Err(format!("this plugin may not reach {host}"));
    }
    // An address that names the computer's own network is refused whatever the manifest
    // says: a plugin that may reach a host must not reach the things behind the host's door.
    if is_private(&host) {
        return Err(format!("this plugin may not reach {host}"));
    }
    let answer = fetch_bytes(&url, body.as_deref(), &headers)?;
    Ok(Answer { message: format!("Fetched {url}."), status: answer.status, body: answer.body })
}

/// What a fetch brought back.
struct Fetched {
    /// The status the server answered with.
    status: u16,
    /// The body, as text.
    body: String,
}

/// The host an address names.
///
/// The host is the part before the path, without the port and without the scheme. A name
/// that cannot be read is refused: there is no address to check it against.
fn host_of(url: &str) -> Result<String, String> {
    let url = url.trim();
    let rest = match url.split_once("://") {
        Some((scheme, rest)) => {
            if !matches!(scheme, "http" | "https") {
                return Err(format!("this plugin may not reach {scheme}://"));
            }
            rest
        }
        None => return Err("this plugin may not reach an address without a scheme".to_string()),
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // The user part of the address is not part of the host.
    let authority = authority.rsplit_once('@').map(|(_, a)| a).unwrap_or(authority);
    let host = authority.rsplit_once(':').map(|(h, _)| h).unwrap_or(authority);
    if host.is_empty() {
        return Err("this plugin may not reach an address without a host".to_string());
    }
    Ok(host.trim_matches(['[', ']']).to_ascii_lowercase())
}

/// Fetches an address with curl, which the board already needs.
fn fetch_bytes(url: &str, body: Option<&str>, headers: &[Header]) -> Result<Fetched, String> {
    let mut command = std::process::Command::new("curl");
    command.args(["-sS", "-L", "--write-out", "\n%{http_code}"]);
    command.arg("--max-time").arg(TIMEOUT.as_secs().to_string());
    command.arg(url);
    if let Some(body) = body {
        command.arg("--data-binary").arg(body);
    }
    for header in headers {
        command.arg("-H").arg(format!("{}: {}", header.name, header.value));
    }
    let out = command.output().map_err(|e| format!("cannot fetch {url}: {e}"))?;
    if !out.status.success() {
        return Err(format!("cannot fetch {url}: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    // The status is written last, after a newline curl put there.
    let Some(cut) = text.rfind('\n') else {
        return Err(format!("{url} gave no answer"));
    };
    let status = text[cut + 1..].trim().to_string();
    text.truncate(cut);
    let status: u16 = status.parse().map_err(|_| format!("{url} gave no status"))?;
    if text.len() > MAX_BYTES {
        return Err(format!("{url} sent more than the board will hold"));
    }
    Ok(Fetched { status, body: text })
}

/// True when an address is one the host should never reach, whatever a manifest says.
///
/// A host that names a private address is refused: it can reach the computer's own network
/// and the things behind it. The list covers the ranges that are not routable on the public
/// internet.
pub fn is_private(host: &str) -> bool {
    // A name is not an address; it is checked against the list the manifest names, and the
    // host is resolved by curl when the request goes out.
    let Ok(ip) = host.parse::<IpAddr>() else {
        return false;
    };
    match ip {
        IpAddr::V4(v4) => {
            v4.is_private() || v4.is_loopback() || v4.is_link_local() || v4.is_broadcast() ||
            // 100.64.0.0/10, the addresses a network provider hands out.
            (v4.octets()[0] == 100 && (v4.octets()[1] & 0b1100_0000) == 0b0100_0000) ||
            // 0.0.0.0/8, "this network".
            v4.octets()[0] == 0
        }
        IpAddr::V6(v6) => {
            v6.is_loopback() || v6.is_unspecified() ||
            // fc00::/7, the unique local addresses.
            (v6.segments()[0] & 0xfe00) == 0xfc00 ||
            // fe80::/10, the link local addresses.
            (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(permissions: &str) -> PluginManifest {
        PluginManifest::parse(&format!(
            r#"{{"manifest_version":"0.3","name":"p","version":"1.0.0",
               "craft_zero":{{"transport":"wasm","entry":"p.wasm","permissions":{permissions}}}}}"#
        ))
        .unwrap()
    }

    #[test]
    fn the_host_of_an_address_is_read_from_the_address() {
        assert_eq!(host_of("https://api.github.com/repos").unwrap(), "api.github.com");
        assert_eq!(host_of("http://example.test:8080/x").unwrap(), "example.test");
        assert_eq!(host_of("https://user:pw@api.test/v1").unwrap(), "api.test");
    }

    #[test]
    fn an_address_without_a_scheme_or_a_host_is_refused() {
        assert!(host_of("api.github.com/x").is_err());
        assert!(host_of("https://").is_err());
        assert!(host_of("ftp://api.test/x").is_err());
    }

    #[test]
    fn a_plugin_may_reach_only_the_hosts_it_named() {
        let m = manifest(r#"[{"net":["api.github.com"]}]"#);
        assert!(m.reaches("api.github.com"));
        assert!(m.reaches("API.GitHub.com"));
        assert!(!m.reaches("evil.test"));
        // A host that is only a suffix of the named one is not the named one.
        assert!(!m.reaches("notapi.github.com"));
    }

    #[test]
    fn a_wildcard_covers_the_hosts_under_it_and_no_further() {
        let m = manifest(r#"[{"net":["*.github.com"]}]"#);
        assert!(m.reaches("api.github.com"));
        assert!(m.reaches("github.com"));
        assert!(!m.reaches("github.com.evil.test"));
        assert!(!m.reaches("evil.test"));
    }

    #[test]
    fn a_plugin_that_named_no_host_reaches_none() {
        let m = manifest("[]");
        assert!(!m.reaches("api.github.com"));
    }

    #[test]
    fn a_private_address_is_one_the_board_will_not_reach() {
        assert!(is_private("127.0.0.1"));
        assert!(is_private("192.168.1.1"));
        assert!(is_private("10.0.0.1"));
        assert!(is_private("169.254.1.1"));
        assert!(is_private("::1"));
        assert!(is_private("fd00::1"));
        // A name on the internet is not a private address; the manifest is what checks it.
        assert!(!is_private("api.github.com"));
        assert!(!is_private("93.184.216.34"));
    }
}
