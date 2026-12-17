//! Installing a newer release from inside the app, when the user asks: download its disk
//! image, check it against the release's checksum, copy the app beside this one and swap
//! it in, then reopen. The same steps as `packaging/macos/install.sh`, with the same trust:
//! the checksum catches a broken download, not a tampered release.
//!
//! None of this runs Git, so it spawns `hdiutil`, `ditto` and `open` directly.

use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use sha2::{Digest, Sha256};

use crate::{github::Endpoints, update_check::Version};

/// Where release files are downloaded from, under GitHub's web address.
const RELEASE_DOWNLOADS: &str = "/xiangzhe0812/ramus/releases/download";
/// The file listing each release file's SHA-256, published beside the disk image.
const CHECKSUMS_FILE: &str = "SHA256SUMS.txt";
/// How long to wait for GitHub to answer. The download itself may take longer.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// How much of the disk image to read between progress reports and cancel checks.
const CHUNK_BYTES: usize = 64 * 1024;
/// How often the relaunch helper looks for this process to have quit.
const RELAUNCH_POLL: &str = "0.2";

/// Where an install is up to, for the dialog to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Downloading the disk image; the percentage, when GitHub said how big it is.
    Downloading(Option<u8>),
    /// Checking the download against the release's checksum.
    Checking,
    /// Copying the new app into place.
    Installing,
}

/// The app bundle this process runs from, when it is one that can be replaced: a
/// `Ramus.app` in a folder this user can write to. `None` for `cargo run` builds.
pub fn installed_app() -> Option<PathBuf> {
    let executable = std::env::current_exe().ok()?.canonicalize().ok()?;
    // …/Ramus.app/Contents/MacOS/Ramus
    let app = executable.parent()?.parent()?.parent()?;
    if app.extension()? != "app" {
        return None;
    }
    let folder = app.parent()?;
    let writable = !fs::metadata(folder).ok()?.permissions().readonly()
        && tempfile::tempfile_in(folder).is_ok();
    writable.then(|| app.to_path_buf())
}

/// The disk image's name in `version`'s release.
fn disk_image_name(version: Version) -> String {
    let number = version.to_string();
    let number = number.trim_start_matches('v');
    format!("Ramus-{number}-arm64.dmg")
}

/// The SHA-256 that `checksums` (a `shasum` listing) gives for `file`, in lowercase hex.
fn expected_checksum(checksums: &str, file: &str) -> Option<String> {
    checksums.lines().find_map(|line| {
        let (sum, name) = line.split_once(char::is_whitespace)?;
        let name = name.trim_start().trim_start_matches('*');
        (name == file && sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| sum.to_ascii_lowercase())
    })
}

/// An HTTP client for release downloads. They redirect to GitHub's file storage, and
/// carry no token, so following redirects is safe here.
fn download_agent() -> ureq::Agent {
    let builder = ureq::Agent::config_builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_recv_response(Some(CONNECT_TIMEOUT))
        .http_status_as_error(false);
    // Tests talk to a local fake over plain http; the real app never leaves https.
    #[cfg(not(test))]
    let builder = builder.https_only(true);
    builder.build().into()
}

/// Downloads `version`'s disk image into `folder` and checks it against the release's
/// checksum, returning its path. Blocks, so run it on a background executor. Stops early,
/// with an error, once `cancelled` is set.
pub fn download_release(
    endpoints: &Endpoints,
    version: Version,
    folder: &Path,
    cancelled: &AtomicBool,
    report: &mut dyn FnMut(Stage),
) -> Result<PathBuf, String> {
    let agent = download_agent();
    let dmg = disk_image_name(version);
    let release = format!("{}{RELEASE_DOWNLOADS}/{version}", endpoints.web);
    let get = |file: &str| {
        let response = agent
            .get(format!("{release}/{file}"))
            .header("User-Agent", format!("Ramus/{}", env!("CARGO_PKG_VERSION")))
            .call()
            .map_err(|error| format!("couldn't reach GitHub: {error}"))?;
        match response.status().as_u16() {
            200 => Ok(response),
            404 => Err(format!(
                "{version} isn't ready to download yet. Try again in a few minutes."
            )),
            status => Err(format!("GitHub answered {status} for {file}")),
        }
    };

    let mut checksums = String::new();
    get(CHECKSUMS_FILE)?
        .into_body()
        .into_reader()
        .read_to_string(&mut checksums)
        .map_err(|error| format!("couldn't read {CHECKSUMS_FILE}: {error}"))?;
    let expected = expected_checksum(&checksums, &dmg)
        .ok_or_else(|| format!("{CHECKSUMS_FILE} doesn't list {dmg}"))?;

    report(Stage::Downloading(Some(0)));
    let response = get(&dmg)?;
    let total = response
        .headers()
        .get("content-length")
        .and_then(|length| length.to_str().ok()?.parse::<u64>().ok())
        .filter(|total| *total > 0);
    let path = folder.join(&dmg);
    let mut file =
        fs::File::create(&path).map_err(|error| format!("couldn't save {dmg}: {error}"))?;
    let mut reader = response.into_body().into_reader();
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; CHUNK_BYTES];
    let mut received = 0u64;
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return Err("the update was cancelled".into());
        }
        let read = reader
            .read(&mut buffer)
            .map_err(|error| format!("the download of {dmg} broke off: {error}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read])
            .map_err(|error| format!("couldn't save {dmg}: {error}"))?;
        received += read as u64;
        report(Stage::Downloading(
            total.map(|total| (received.min(total) * 100 / total) as u8),
        ));
    }

    report(Stage::Checking);
    let actual: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if actual != expected {
        return Err(format!(
            "{dmg} doesn't match its checksum; nothing was installed."
        ));
    }
    Ok(path)
}

/// Opens the disk image at `dmg` and puts the `Ramus.app` in it in place of `app`. Blocks.
pub fn install_disk_image(dmg: &Path, app: &Path) -> Result<(), String> {
    let volume = tempfile::tempdir().map_err(|error| format!("couldn't make a folder: {error}"))?;
    let attached = Command::new("hdiutil")
        .args(["attach", "-quiet", "-nobrowse", "-readonly", "-mountpoint"])
        .arg(volume.path())
        .arg(dmg)
        .status()
        .map_err(|error| format!("couldn't run hdiutil: {error}"))?;
    if !attached.success() {
        return Err("couldn't open the disk image".into());
    }
    let result = replace_app(&volume.path().join("Ramus.app"), app);
    let _ = Command::new("hdiutil")
        .args(["detach", "-quiet"])
        .arg(volume.path())
        .status();
    result
}

/// Copies `new_app` beside `app`, then swaps it in, so a failed copy leaves the old app.
fn replace_app(new_app: &Path, app: &Path) -> Result<(), String> {
    if !new_app.is_dir() {
        return Err("the disk image has no Ramus.app in it".into());
    }
    let folder = app.parent().ok_or("the app has no folder")?;
    let staged = folder.join(".Ramus.app.installing");
    let _ = fs::remove_dir_all(&staged);
    let copied = Command::new("ditto")
        .arg(new_app)
        .arg(&staged)
        .status()
        .map_err(|error| format!("couldn't run ditto: {error}"))?;
    if !copied.success() {
        let _ = fs::remove_dir_all(&staged);
        return Err("couldn't copy the new Ramus.app".into());
    }
    fs::remove_dir_all(app).map_err(|error| format!("couldn't remove the old app: {error}"))?;
    fs::rename(&staged, app).map_err(|error| format!("couldn't move the new app in: {error}"))
}

/// Starts a helper that reopens `app` once this process has quit. The caller quits next.
pub fn reopen_after_quit(app: &Path) -> Result<(), String> {
    Command::new("/bin/sh")
        .arg("-c")
        .arg(format!(
            r#"while kill -0 "$1" 2>/dev/null; do sleep {RELAUNCH_POLL}; done; open "$2""#
        ))
        .arg("reopen-ramus")
        .arg(std::process::id().to_string())
        .arg(app)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("couldn't reopen Ramus: {error}"))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::*;
    use crate::github::fake::Fake;

    const DOWNLOADS: &str = "/xiangzhe0812/ramus/releases/download/v9.9.9";
    const IMAGE: &str = "pretend disk image";

    fn version() -> Version {
        Version::parse_tag("v9.9.9").unwrap()
    }

    fn sha256(text: &str) -> String {
        Sha256::digest(text.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    fn download(fake: &Fake) -> (Result<PathBuf, String>, tempfile::TempDir, Vec<Stage>) {
        let address = fake.serve();
        let endpoints = Endpoints {
            web: address.clone(),
            api: address,
        };
        let folder = tempfile::tempdir().unwrap();
        let mut stages = Vec::new();
        let result = download_release(
            &endpoints,
            version(),
            folder.path(),
            &AtomicBool::new(false),
            &mut |stage| stages.push(stage),
        );
        (result, folder, stages)
    }

    #[test]
    fn the_checksum_is_the_one_listed_for_the_disk_image() {
        let listing = format!(
            "{}  Ramus-9.9.8-arm64.dmg\n{}  Ramus-9.9.9-arm64.dmg\n",
            "a".repeat(64),
            "B".repeat(64)
        );

        let sum = expected_checksum(&listing, "Ramus-9.9.9-arm64.dmg");

        assert_eq!(sum, Some("b".repeat(64)));
    }

    #[test]
    fn a_download_that_matches_its_checksum_is_kept() {
        let listing = format!("{}  Ramus-9.9.9-arm64.dmg\n", sha256(IMAGE));
        let fake = Fake::default()
            .reply(&format!("{DOWNLOADS}/SHA256SUMS.txt"), &[&listing])
            .reply(&format!("{DOWNLOADS}/Ramus-9.9.9-arm64.dmg"), &[IMAGE]);

        let (result, _folder, stages) = download(&fake);

        let path = result.expect("the download is kept");
        assert_eq!(fs::read_to_string(path).unwrap(), IMAGE);
        assert_eq!(stages.first(), Some(&Stage::Downloading(Some(0))));
        assert!(
            stages.contains(&Stage::Downloading(Some(100))),
            "{stages:?}"
        );
        assert_eq!(stages.last(), Some(&Stage::Checking));
    }

    #[test]
    fn a_download_that_does_not_match_its_checksum_is_refused() {
        let listing = format!("{}  Ramus-9.9.9-arm64.dmg\n", sha256("something else"));
        let fake = Fake::default()
            .reply(&format!("{DOWNLOADS}/SHA256SUMS.txt"), &[&listing])
            .reply(&format!("{DOWNLOADS}/Ramus-9.9.9-arm64.dmg"), &[IMAGE]);

        let (result, _folder, _) = download(&fake);

        let error = result.expect_err("a mismatch is refused");
        assert!(error.contains("doesn't match its checksum"), "{error}");
    }

    #[test]
    fn a_release_whose_files_are_not_published_yet_says_to_try_again_later() {
        let fake = Fake::default().reply(&format!("{DOWNLOADS}/SHA256SUMS.txt"), &["STATUS 404"]);

        let (result, _folder, _) = download(&fake);

        let error = result.expect_err("nothing to download yet");
        assert!(error.contains("isn't ready to download yet"), "{error}");
    }

    #[test]
    fn a_new_app_takes_the_old_ones_place() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path().join("Ramus.app");
        let new_app = folder.path().join("volume").join("Ramus.app");
        fs::create_dir_all(&app).unwrap();
        fs::write(app.join("version"), "old").unwrap();
        fs::create_dir_all(&new_app).unwrap();
        fs::write(new_app.join("version"), "new").unwrap();

        replace_app(&new_app, &app).unwrap();

        assert_eq!(fs::read_to_string(app.join("version")).unwrap(), "new");
        assert!(!folder.path().join(".Ramus.app.installing").exists());
    }

    #[test]
    fn a_disk_image_without_the_app_leaves_the_old_one_in_place() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path().join("Ramus.app");
        fs::create_dir_all(&app).unwrap();
        fs::write(app.join("version"), "old").unwrap();

        let result = replace_app(&folder.path().join("missing").join("Ramus.app"), &app);

        assert!(result.is_err());
        assert_eq!(fs::read_to_string(app.join("version")).unwrap(), "old");
    }
}
