//! The marketplace: a list of plugins someone published, and the trust the board puts in them.
//!
//! The registry is a plain file of JSON, served from anywhere. It holds metadata and a signature,
//! never the plugin itself: the module is fetched from where the entry points to. So a registry
//! that is broken or tampered with cannot hand the board a plugin that passes the signature.
//!
//! The signature is over the module's digest, made with the publisher's key. The board pins that
//! key the first time it sees it, and refuses the publisher's later plugins when the key changes
//! until the user says so.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// One plugin in the registry.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Entry {
    /// The plugin's name, as in its manifest.
    pub name: String,
    /// Its version.
    pub version: String,
    /// What it does, in a sentence.
    #[serde(default)]
    pub description: String,
    /// Where the module is.
    pub url: String,
    /// Where the manifest is, beside the module. Empty means it sits next to the module's
    /// own name, which is where the publish script puts it.
    #[serde(default)]
    pub manifest_url: String,
    /// The module's digest, in hex.
    pub digest: String,
    /// The publisher's public key, in hex.
    pub publisher_key: String,
    /// The signature of the digest, in base64.
    pub signature: String,
}

/// The whole registry.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Registry {
    /// The plugins it lists.
    pub plugins: Vec<Entry>,
}

impl Registry {
    /// Reads a registry from its JSON.
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        serde_json::from_str(text).map_err(|e| anyhow::anyhow!("this registry is not valid: {e}"))
    }

    /// The entry for a plugin, by name.
    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.plugins.iter().find(|p| p.name == name)
    }
}

/// The digest of a module, in hex. The signature is over this.
pub fn digest(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Checks a signature against the publisher's key.
///
/// The key is a P-256 public key in its compressed form, in hex, and the signature is the raw
/// 64 bytes of an ECDSA signature over the digest, in base64.
pub fn verify(entry: &Entry, bytes: &[u8]) -> anyhow::Result<()> {
    use p256::ecdsa::signature::hazmat::PrehashVerifier;
    use p256::ecdsa::{Signature, VerifyingKey};

    let key =
        hex_to_bytes(&entry.publisher_key).ok_or_else(|| anyhow::anyhow!("the publisher's key is not valid hex"))?;
    let key = VerifyingKey::from_sec1_bytes(&key)
        .map_err(|e| anyhow::anyhow!("the publisher's key is not a valid key: {e}"))?;
    let signature =
        base64_to_bytes(&entry.signature).ok_or_else(|| anyhow::anyhow!("the signature is not valid base64"))?;
    let signature = Signature::from_slice(&signature)
        .map_err(|e| anyhow::anyhow!("the signature is not a valid signature: {e}"))?;
    // The signature is over the digest, the way `openssl dgst -sha256 -sign` makes it: the
    // module is hashed once and that hash is signed.
    let digest = Sha256::digest(bytes);
    key.verify_prehash(&digest, &signature).map_err(|_| anyhow::anyhow!("the signature does not match the plugin"))
}

/// The bytes of a hex string.
fn hex_to_bytes(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

/// The bytes of a base64 string, with or without the padding.
fn base64_to_bytes(text: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    let text = text.trim();
    let engine = base64::engine::general_purpose::STANDARD;
    engine.decode(text).ok().or_else(|| {
        let padded = format!("{text}{}", "=".repeat((4 - text.len() % 4) % 4));
        engine.decode(padded).ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A publisher's key, and a signature made with it. The byte says which key, so a test can
    /// make two of them and mix them.
    fn signed(seed: u8) -> (String, String, Vec<u8>) {
        let (key, signature) = key_and_signature(seed);
        (key, signature, b"a plugin module".to_vec())
    }

    /// A key and the signature it makes over the module's digest.
    fn key_and_signature(seed: u8) -> (String, String) {
        use base64::Engine;
        use p256::ecdsa::signature::hazmat::PrehashSigner;
        use p256::ecdsa::{Signature, SigningKey};

        // The key is only for this test, so a fixed one is fine and keeps the test steady.
        let key = SigningKey::from_bytes(&[seed; 32].into()).unwrap();
        let digest = Sha256::digest(b"a plugin module");
        // Signed over the digest, the way openssl signs a file's hash.
        let signature: Signature = key.sign_prehash(&digest).unwrap();
        let key = key.verifying_key().to_sec1_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>();
        let signature = base64::engine::general_purpose::STANDARD.encode(signature.to_bytes());
        (key, signature)
    }

    fn entry(key: &str, signature: &str, bytes: &[u8]) -> Entry {
        Entry {
            name: "hello".into(),
            version: "1.0.0".into(),
            description: String::new(),
            url: "https://a.test/hello.wasm".into(),
            manifest_url: String::new(),
            digest: digest(bytes),
            publisher_key: key.into(),
            signature: signature.into(),
        }
    }

    #[test]
    fn a_signed_plugin_passes_the_check() {
        let (key, signature, bytes) = signed(7);
        let entry = entry(&key, &signature, &bytes);
        assert!(verify(&entry, &bytes).is_ok());
    }

    #[test]
    fn a_changed_plugin_fails_the_check() {
        let (key, signature, bytes) = signed(7);
        let entry = entry(&key, &signature, &bytes);
        // One byte changed in the module: the signature no longer matches.
        let mut changed = bytes.clone();
        changed[0] ^= 1;
        let err = verify(&entry, &changed).unwrap_err().to_string();
        assert!(err.contains("signature does not match"), "{err}");
    }

    #[test]
    fn a_signature_from_another_key_fails_the_check() {
        let bytes = b"a plugin module".to_vec();
        // The key is one publisher's, the signature another's: they do not go together.
        let (other_key, _) = key_and_signature(9);
        let (_, other_signature) = key_and_signature(8);
        let entry = entry(&other_key, &other_signature, &bytes);
        assert!(verify(&entry, &bytes).is_err());
    }

    #[test]
    fn a_registry_names_the_plugins_it_lists() {
        let (key, signature, bytes) = signed(7);
        let mut entry = entry(&key, &signature, &bytes);
        entry.name = "hello".into();
        let registry = Registry::parse(&serde_json::json!({ "plugins": [entry] }).to_string()).unwrap();
        assert_eq!(registry.plugins.len(), 1);
        assert!(registry.find("hello").is_some());
        assert!(registry.find("other").is_none());
    }

    #[test]
    fn the_digest_of_the_same_bytes_is_always_the_same() {
        assert_eq!(digest(b"abc"), digest(b"abc"));
        assert_ne!(digest(b"abc"), digest(b"abd"));
    }
}

#[cfg(test)]
mod publish_tests {
    use super::*;

    /// The entry the publish script writes, checked the way the board checks it.
    #[test]
    fn an_entry_from_the_publish_script_passes_the_check() {
        use base64::Engine;
        use p256::ecdsa::signature::hazmat::PrehashSigner;
        use p256::ecdsa::{Signature, SigningKey};

        let key = SigningKey::from_bytes(&[3u8; 32].into()).unwrap();
        let bytes = b"the module";
        let digest = Sha256::digest(bytes);
        let signature: Signature = key.sign_prehash(&digest).unwrap();
        let entry = Entry {
            name: "hello".into(),
            version: "1.0.0".into(),
            description: String::new(),
            url: "https://a.test/hello.wasm".into(),
            manifest_url: String::new(),
            digest: super::digest(bytes),
            publisher_key: key.verifying_key().to_sec1_bytes().iter().map(|b| format!("{b:02x}")).collect(),
            signature: base64::engine::general_purpose::STANDARD.encode(signature.to_bytes()),
        };
        assert!(verify(&entry, bytes).is_ok());
    }
}
