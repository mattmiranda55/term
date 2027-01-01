//! Finds a newer release of Term on GitHub, and checks that it was signed with Term's own key.

use std::error::Error;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use rune_update::feed::{CheckCtx, Feed, FeedOutcome, StaticJsonFeed};
use rune_update::model::{BuildChannel, InstallKind, Payload, TargetArch, TargetOs, TargetPlatform};
use rune_update::transport::{HttpRequest, Transport, copy_verified};
use rune_update::trust::{TargetSigningMeta, TrustPolicy};

pub type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

/// scripts/publish.sh adds this file to every release. It says what the newest version is, and has its signatures.
const MANIFEST: &str = "https://github.com/mattmiranda55/term/releases/latest/download/latest.json";
/// scripts/make-update-key.sh fills this in. Term looks for no updates while it is empty.
const KEY: &str = include_str!("../update-key.pub");

/// What the signatures are made for. scripts/publish.sh uses the same names.
pub const APP: &str = "term";
pub const ARTIFACT: &str = "app";
pub const CHANNEL: &str = "stable";

/// Where updates come from, and the key that they must be signed with.
pub struct Source {
    pub manifest: String,
    pub key: [u8; 32],
}

/// A newer version whose signature was right.
#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    payload: Payload,
}

impl Source {
    pub fn official() -> Result<Source> {
        let key = read_key(KEY).ok_or("this version of Term has no key for updates")?;
        Ok(Source { manifest: MANIFEST.to_string(), key })
    }

    /// The newest release, when it is newer than `current`.
    pub fn find(&self, web: &dyn Transport, current: &str) -> Result<Option<Release>> {
        let platform = platform();
        let context = CheckCtx {
            transport: web,
            platform,
            current_version: current,
            installed_sha256: None,
            build_channel: BuildChannel::Stable,
            feed_channel: CHANNEL,
            rollout_bucket: 0,
            preferred_targets: &[],
            cache: None,
        };
        let feed = StaticJsonFeed::new(&self.manifest).with_expected_identity(APP, ARTIFACT, CHANNEL);
        let FeedOutcome::Available(found) = feed.check(&context)? else { return Ok(None) };
        let (version, payload) = (found.offer.version, found.offer.payload.ok_or("the release has no download")?);
        let signed = TargetSigningMeta {
            app: APP,
            artifact: ARTIFACT,
            channel: CHANNEL,
            sequence: found.offer.sequence.ok_or("the release has no number")?,
            version: &version,
            target_key: platform.target_key(),
            size: payload.size,
            checksum: payload.checksum,
        };
        // By default, this refuses a release without a signature.
        let trust = TrustPolicy { ed25519_public_keys: vec![self.key], ..TrustPolicy::default() };
        trust.verify_target(signed, payload.signature.as_deref(), None)?;
        Ok(Some(Release { version, payload }))
    }
}

/// 64 hexadecimal digits.
fn read_key(text: &str) -> Option<[u8; 32]> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let digits = text.as_bytes().chunks(2).map(|pair| u8::from_str_radix(str::from_utf8(pair).unwrap(), 16).unwrap());
    Some(digits.collect::<Vec<u8>>().try_into().expect("update-key.pub has a key of the wrong length"))
}

fn platform() -> TargetPlatform {
    let arch = if cfg!(target_arch = "aarch64") { TargetArch::Aarch64 } else { TargetArch::X86_64 };
    if cfg!(target_os = "macos") {
        TargetPlatform { os: TargetOs::Macos, arch, install: InstallKind::MacosApp }
    } else {
        TargetPlatform { os: TargetOs::Windows, arch, install: InstallKind::WindowsBundle }
    }
}

impl Release {
    /// Saves the download in an empty folder. Fails when it is not exactly what was signed.
    pub fn download(&self, web: &dyn Transport, folder: &Path) -> Result<PathBuf> {
        let request = HttpRequest { url: self.payload.url.clone(), headers: Vec::new(), timeout: None };
        let response = web.get(&request)?;
        if response.status != 200 {
            return Err(format!("GitHub answered with status {}", response.status).into());
        }
        if folder.exists() {
            fs::remove_dir_all(folder)?;
        }
        fs::create_dir_all(folder)?;
        let place = folder.join(if cfg!(windows) { "Term-Setup.exe" } else { "Term.zip" });
        copy_verified(response.body, &mut File::create(&place)?, self.payload.size, self.payload.checksum, |_, _| {})?;
        Ok(place)
    }
}
