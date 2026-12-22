//! Checking for a newer Pixelago (native). The release script publishes `latest.json` (the newest version, its notes,
//! and for each kind of package its address, size and SHA-256) with `latest.json.sig`, an Ed25519 signature of it in
//! hex made with the release key. The app trusts a manifest only if the signature checks with the public key below,
//! so where the files are hosted does not matter: during development pixelago.com, later GitHub releases (the address
//! is per version; the last development manifest can point at the first GitHub release). The check runs on its own
//! thread, at most once a day; it only tells: nothing is downloaded unless the person asks.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde::Deserialize;

/// Where this version looks for newer ones (PIXELAGO_UPDATES_URL overrides it, for testing a release).
pub const MANIFEST_URL: &str = "https://pixelago.com/updates/latest.json";

/// The release key's public half (Ed25519, raw). Its private half signs each release and never leaves the release
/// machine.
const PUBLIC_KEY: [u8; 32] = [
    0x30, 0xa2, 0x2c, 0x94, 0xb9, 0x5e, 0xd1, 0xad, 0x7b, 0xd6, 0xdd, 0x7f, 0xa7, 0xbb, 0x3e, 0x44, 0x2c, 0xec, 0xdb,
    0xff, 0xc8, 0x92, 0xe4, 0x98, 0x9c, 0xda, 0x24, 0xf3, 0xc9, 0xff, 0x71, 0x83,
];

/// The key a test build trusts instead (`PIXELAGO_UPDATE_TEST_KEY` at build time: 64 hex digits), for trying the
/// updater against a manifest signed on the test machine; a release refuses to build with it set.
const TEST_KEY: Option<&str> = option_env!("PIXELAGO_UPDATE_TEST_KEY");

/// Which key this build trusts, as words in the program's own file: the release reads them in each package it is about
/// to publish (the program inside it), and publishes only packages that say "release". A package built with
/// `PIXELAGO_UPDATE_TEST_KEY` set says "test", whatever the environment is when it is released: published, it would
/// trust the test machine's key and could never take a real update. (`main` reads the mark as it starts, so the words
/// are kept in the program; only the one that applies is in it.)
pub static KEY_MARK: &str = if TEST_KEY.is_some() {
    "pixelago-update-key=test"
} else {
    "pixelago-update-key=release"
};

/// This build's version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A signed manifest: the newest version and its packages by kind ("linux-appimage", "linux-tarball", "windows-zip").
#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub notes: String,
    pub files: BTreeMap<String, Package>,
}

/// One package of a release.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Package {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

/// A newer version there is a package of for this installation.
#[derive(Clone, Debug)]
pub struct Available {
    pub version: String,
    pub date: String,
    pub notes: String,
    pub package: Package,
}

/// The kind of package this installation came as.
pub fn kind() -> &'static str {
    if cfg!(windows) {
        "windows-zip"
    } else if crate::installer::appimage().is_some() {
        "linux-appimage"
    } else {
        "linux-tarball"
    }
}

/// The manifest's address.
pub fn url() -> String {
    std::env::var("PIXELAGO_UPDATES_URL").unwrap_or_else(|_| MANIFEST_URL.to_string())
}

/// A version's numbers (major, minor, patch); anything after a '-' or '+' is ignored.
fn numbers(v: &str) -> Option<[u64; 3]> {
    let core = v.trim().trim_start_matches('v').split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    let n = [
        it.next()??,
        it.next().unwrap_or(Some(0))?,
        it.next().unwrap_or(Some(0))?,
    ];
    it.next().is_none().then_some(n)
}

/// Whether version `a` is newer than `b` (false when either cannot be read).
pub fn newer(a: &str, b: &str) -> bool {
    matches!((numbers(a), numbers(b)), (Some(a), Some(b)) if a > b)
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

/// The manifest in `body`, if `sig` (hex) is the release key's signature of exactly those bytes.
pub fn verify(body: &[u8], sig: &str) -> Result<Manifest, String> {
    match TEST_KEY.and_then(from_hex) {
        Some(key) => verify_with(&key, body, sig),
        None => verify_with(&PUBLIC_KEY, body, sig),
    }
}

fn verify_with(key: &[u8], body: &[u8], sig: &str) -> Result<Manifest, String> {
    let sig = from_hex(sig).ok_or("the update's signature is not readable")?;
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
        .verify(body, &sig)
        .map_err(|_| "the update information is not signed by Pixelago's release key".to_string())?;
    serde_json::from_slice(body).map_err(|e| format!("the update information cannot be read ({e})"))
}

/// What a signed manifest offers this installation: a newer version with a package of its kind.
pub fn offer(m: &Manifest, current: &str, kind: &str) -> Option<Available> {
    if !newer(&m.version, current) {
        return None;
    }
    let package = m.files.get(kind)?.clone();
    Some(Available {
        version: m.version.clone(),
        date: m.date.clone(),
        notes: m.notes.clone(),
        package,
    })
}

fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let mut resp = ureq::get(url).call().map_err(|e| format!("{url}: {e}"))?;
    resp.body_mut()
        .with_config()
        .limit(1 << 20)
        .read_to_vec()
        .map_err(|e| format!("{url}: {e}"))
}

/// One check: fetches the manifest and its signature, checks them, and answers what it offers.
fn check(url: &str) -> Result<Option<Available>, String> {
    let body = fetch(url)?;
    let sig = fetch(&format!("{url}.sig"))?;
    let m = verify(&body, &String::from_utf8_lossy(&sig))?;
    Ok(offer(&m, VERSION, kind()))
}

/// What a check found: a newer version for this installation, none, or why it could not tell.
pub type Found = Result<Option<Available>, String>;

/// A check under way (on its own thread).
pub struct Check {
    result: Arc<Mutex<Option<Found>>>,
}

impl Check {
    pub fn start() -> Check {
        let result = Arc::new(Mutex::new(None));
        let r = result.clone();
        let url = url();
        std::thread::spawn(move || {
            let got = check(&url);
            *r.lock().unwrap() = Some(got);
        });
        Check { result }
    }

    /// Its answer, once it has one.
    pub fn poll(&self) -> Option<Found> {
        self.result.lock().unwrap().take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::KeyPair;

    #[test]
    fn versions_compare_by_their_numbers() {
        assert!(newer("0.2.0", "0.1.0"));
        assert!(newer("0.10.0", "0.9.9"));
        assert!(newer("1.0", "0.99.99"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.1.0", "0.2.0"));
        assert!(newer("v0.1.1", "0.1.0-dev"));
        assert!(!newer("garbage", "0.1.0"));
        assert!(!newer("0.2.0.1", "0.1.0"));
    }

    #[test]
    fn only_a_manifest_signed_by_the_key_is_trusted() {
        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = ring::signature::Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let pair = ring::signature::Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
        let key = pair.public_key().as_ref().to_vec();
        let body = br#"{"version": "9.0.0", "notes": "n", "files": {"linux-tarball": {"url": "https://x/p.tar.gz", "size": 3, "sha256": "ab"}}}"#;
        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        let sig = hex(pair.sign(body).as_ref());
        let m = verify_with(&key, body, &sig).unwrap();
        assert_eq!(m.version, "9.0.0");
        let a = offer(&m, "0.1.0", "linux-tarball").unwrap();
        assert_eq!(a.package.url, "https://x/p.tar.gz");
        assert!(offer(&m, "9.0.0", "linux-tarball").is_none(), "not newer");
        assert!(offer(&m, "0.1.0", "windows-zip").is_none(), "no package of that kind");
        // one byte changed, another key, a damaged signature: refused
        let mut changed = body.to_vec();
        changed[14] = b'8';
        assert!(verify_with(&key, &changed, &sig).is_err());
        assert!(verify(body, &sig).is_err());
        assert!(verify_with(&key, body, &sig[2..]).is_err());
        assert!(verify_with(&key, body, "zz").is_err());
    }
}
