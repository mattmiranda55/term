//! Updates from a pretend web, signed with a key that only the test has.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use rune_update::packaging::manifest::{
    Ed25519Keypair, ManifestBuildInput, TargetArtifactInput, build_and_sign_manifest, generate_keypair, sha256_checksum,
};
use rune_update::transport::{HttpRequest, HttpResponse, Transport, TransportError};

use super::desk::Desk;
use crate::release::{APP, ARTIFACT, CHANNEL, Release, Source};
use crate::system::tests::asked;

const MANIFEST: &str = "https://example.com/latest.json";
const DOWNLOAD: &str = "https://example.com/v2/download";

struct Web(HashMap<&'static str, Vec<u8>>);

impl Transport for Web {
    fn get(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
        let found = self.0.get(request.url.as_str()).cloned();
        let status = if found.is_some() { 200 } else { 404 };
        Ok(HttpResponse { status, headers: Vec::new(), body: Box::new(std::io::Cursor::new(found.unwrap_or_default())) })
    }
}

fn manifest(version: &str, file: &[u8], key: Option<&Ed25519Keypair>) -> String {
    let targets = ["darwin-aarch64", "darwin-x86_64", "windows-x86_64"].map(|target| TargetArtifactInput {
        target_key: target.to_string(),
        url: DOWNLOAD.to_string(),
        size: file.len() as u64,
        checksum: sha256_checksum(file),
        patches: Vec::new(),
    });
    let release = ManifestBuildInput {
        app: APP.to_string(),
        artifact: ARTIFACT.to_string(),
        channel: CHANNEL.to_string(),
        sequence: 2,
        version: version.to_string(),
        rollout_percent: 100,
        required: false,
        notes: None,
        targets: targets.to_vec(),
    };
    build_and_sign_manifest(&release, key.map(|key| key.secret_key())).unwrap()
}

fn web(manifest: String, file: &[u8]) -> Web {
    Web(HashMap::from([(MANIFEST, manifest.into_bytes()), (DOWNLOAD, file.to_vec())]))
}

fn source(key: &Ed25519Keypair) -> Source {
    Source { manifest: MANIFEST.to_string(), key: key.public_key }
}

fn folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("term-update-{name}-{}", std::process::id()))
}

#[test]
fn the_key_in_term_refuses_other_keys() {
    let key = generate_keypair().unwrap();
    let web = web(manifest("2.0.0", b"new", Some(&key)), b"new");
    let source = Source { manifest: MANIFEST.to_string(), ..Source::official() };
    assert!(source.find(&web, "1.0.0").is_err());
}

#[test]
fn a_newer_signed_release_is_found_and_downloaded() {
    let key = generate_keypair().unwrap();
    let web = web(manifest("2.0.0", b"new", Some(&key)), b"new");
    let update = source(&key).find(&web, "1.9.9").unwrap().unwrap();
    assert_eq!(update.version, "2.0.0");
    let folder = folder("download");
    let file = update.download(&web, &folder).unwrap();
    assert_eq!(fs::read(file).unwrap(), b"new");
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_same_or_an_older_release_is_no_update() {
    let key = generate_keypair().unwrap();
    let web = web(manifest("2.0.0", b"new", Some(&key)), b"new");
    assert!(source(&key).find(&web, "2.0.0").unwrap().is_none());
    assert!(source(&key).find(&web, "2.1.0").unwrap().is_none());
}

#[test]
fn a_release_without_the_right_signature_is_refused() {
    let key = generate_keypair().unwrap();
    let other = generate_keypair().unwrap();
    for signed in [manifest("2.0.0", b"new", None), manifest("2.0.0", b"new", Some(&other))] {
        assert!(source(&key).find(&web(signed, b"new"), "1.0.0").is_err());
    }
}

#[test]
fn a_signature_does_not_fit_another_version() {
    let key = generate_keypair().unwrap();
    let changed = manifest("2.0.0", b"new", Some(&key)).replace("2.0.0", "3.0.0");
    assert!(source(&key).find(&web(changed, b"new"), "1.0.0").is_err());
}

#[test]
fn a_download_that_was_changed_is_refused() {
    let key = generate_keypair().unwrap();
    for file in [&b"bad"[..], b"ne", b"new and more"] {
        let web = web(manifest("2.0.0", b"new", Some(&key)), file);
        let update = source(&key).find(&web, "1.0.0").unwrap().unwrap();
        let folder = folder(&format!("changed-{}", file.len()));
        assert!(update.download(&web, &folder).is_err());
        fs::remove_dir_all(folder).unwrap();
    }
}

fn release() -> Release {
    let key = generate_keypair().unwrap();
    source(&key).find(&web(manifest("2.0.0", b"new", Some(&key)), b"new"), "1.0.0").unwrap().unwrap()
}

#[test]
fn a_found_update_shows_a_button_that_asks() {
    let mut desk = Desk::new();
    assert!(!desk.has("update"));
    desk.runtime.update(|term, tx| term.checked(Ok(Some(release())), false, tx));
    desk.settle();
    assert!(asked().is_empty());
    assert_eq!(desk.runtime.state.tray_shows.update.as_deref(), Some("2.0.0"));
    desk.click_on("update");
    // A test does not run as an installed app.
    let detail = "This copy of Term cannot update itself. You can download the new one from GitHub.";
    assert_eq!(asked(), [format!("Term 2.0.0 is out | {detail} | Open Download Page")]);
    assert!(desk.has("update"));
}

#[test]
fn a_failed_check_keeps_the_update_that_was_found() {
    let mut desk = Desk::new();
    desk.runtime.update(|term, tx| {
        term.checked(Ok(Some(release())), false, tx);
        term.checked(Err("no connection".into()), false, tx);
    });
    desk.settle();
    assert!(desk.has("update"));
    desk.runtime.update(|term, tx| term.checked(Ok(None), false, tx));
    desk.settle();
    assert!(!desk.has("update"));
}

#[cfg(target_os = "macos")]
mod mac {
    use std::path::Path;
    use std::process::Command;

    use super::*;
    use crate::update::{replace, unpack};

    /// An app that is signed the way Term is, and whose resource says `word`.
    fn app(place: &Path, word: &str) {
        fs::create_dir_all(place.join("Contents/MacOS")).unwrap();
        fs::create_dir_all(place.join("Contents/Resources")).unwrap();
        fs::copy("Info.plist", place.join("Contents/Info.plist")).unwrap();
        fs::copy("/usr/bin/true", place.join("Contents/MacOS/Term")).unwrap();
        fs::write(place.join("Contents/Resources/word"), word).unwrap();
        run(Command::new("codesign").args(["--force", "--sign", "-"]).arg(place));
    }

    fn zip(app: &Path, file: &Path) {
        run(Command::new("ditto").args(["-c", "-k", "--keepParent"]).arg(app).arg(file));
    }

    fn run(command: &mut Command) {
        assert!(command.output().unwrap().status.success());
    }

    fn word(app: &Path) -> String {
        fs::read_to_string(app.join("Contents/Resources/word")).unwrap()
    }

    fn names(folder: &Path) -> Vec<String> {
        fs::read_dir(folder).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap()).collect()
    }

    #[test]
    fn the_new_app_takes_the_place_of_the_old_one() {
        let root = folder("replace");
        app(&root.join("new/Term.app"), "new");
        app(&root.join("Applications/My Term.app"), "old");
        zip(&root.join("new/Term.app"), &root.join("Term.zip"));
        let installed = root.join("Applications/My Term.app");
        let new = unpack(&root.join("Term.zip"), &installed).unwrap();
        assert_eq!(word(&installed), "old");
        replace(&installed, &new).unwrap();
        assert_eq!(word(&installed), "new");
        assert_eq!(names(&root.join("Applications")), ["My Term.app"]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_damaged_app_leaves_the_old_one_alone() {
        let root = folder("damaged");
        app(&root.join("new/Term.app"), "new");
        fs::write(root.join("new/Term.app/Contents/Resources/word"), "damaged").unwrap();
        app(&root.join("Applications/Term.app"), "old");
        zip(&root.join("new/Term.app"), &root.join("Term.zip"));
        let installed = root.join("Applications/Term.app");
        assert!(unpack(&root.join("Term.zip"), &installed).is_err());
        assert_eq!(word(&installed), "old");
        assert_eq!(names(&root.join("Applications")), ["Term.app"]);
        fs::remove_dir_all(root).unwrap();
    }
}
