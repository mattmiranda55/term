//! Finds a newer release of Term on GitHub, checks that it was signed with Term's own key, and installs it.

use std::error::Error;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;

use rune_update::feed::{CheckCtx, Feed, FeedOutcome, StaticJsonFeed};
use rune_update::model::{BuildChannel, InstallKind, Payload, TargetArch, TargetOs, TargetPlatform};
use rune_update::transport::{HttpRequest, Transport, copy_verified};
use rune_update::trust::{TargetSigningMeta, TrustPolicy};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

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
#[derive(Debug)]
pub struct Update {
    pub version: String,
    payload: Payload,
}

impl Source {
    /// None while Term has no key yet.
    pub fn official() -> Option<Source> {
        Some(Source { manifest: MANIFEST.to_string(), key: read_key(KEY)? })
    }

    /// The newest release, when it is newer than `current`.
    pub fn find(&self, web: &dyn Transport, current: &str) -> Result<Option<Update>> {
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
        Ok(Some(Update { version, payload }))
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

impl Update {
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

/// The installed copy of Term that is running. None when it cannot replace itself: then it does not run as an app, or
/// was not installed, or is in a folder that it may not change.
pub fn installed() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    #[cfg(target_os = "macos")]
    {
        let app = program.ancestors().nth(3).filter(|app| app.extension().is_some_and(|end| end == "app"))?;
        (crate::mac::original_place(app).is_none() && crate::mac::can_write(app.parent()?)).then(|| app.to_path_buf())
    }
    #[cfg(windows)]
    program.with_file_name("unins000.exe").exists().then_some(program)
}

/// Unpacks the download next to the app, so that nothing of the app changes before all of it is there.
#[cfg(target_os = "macos")]
pub fn unpack(download: &Path, app: &Path) -> Result<PathBuf> {
    let folder = app.with_file_name(format!(".Term-update-{}", std::process::id()));
    let new = folder.join("Term.app");
    let unpacked = run(Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(download).arg(&folder))
        .and_then(|()| run(Command::new("/usr/bin/codesign").args(["--verify", "--strict"]).arg(&new)));
    if let Err(error) = unpacked {
        let _ = fs::remove_dir_all(&folder);
        return Err(error);
    }
    Ok(new)
}

/// Puts the unpacked app in the place of the old one, which stays when that fails.
#[cfg(target_os = "macos")]
pub fn replace(app: &Path, new: &Path) -> Result<()> {
    let old = new.with_file_name("Old.app");
    let replaced = fs::rename(app, &old).and_then(|()| {
        fs::rename(new, app).inspect_err(|_| {
            let _ = fs::rename(&old, app);
        })
    });
    // The old app is only still here when the new one could not take its place, and neither could the old one again.
    if app.exists() {
        let _ = fs::remove_dir_all(new.parent().unwrap());
    }
    Ok(replaced?)
}

#[cfg(target_os = "macos")]
fn run(command: &mut Command) -> Result<()> {
    let output = command.output()?;
    if output.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&output.stderr).trim().into()) }
}

/// The installer waits until Term has quit, and opens it again.
#[cfg(windows)]
pub fn start_installer(download: &Path) -> Result<()> {
    let wait = format!("/UPDATE={}", std::process::id());
    Command::new(download).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", &wait]).spawn()?;
    Ok(())
}
