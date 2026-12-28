// Adapted from JacaPlan's public updater, copyright (c) 2026 Ryan Marple.
// See ATTRIBUTION.md for licence details.
//! Stage a portable executable beside the running copy. Trust the key built into
//! this copy, never a key or a checksum supplied by the update server.
use super::release::{self, Package};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use ring::signature::{ED25519, UnparsedPublicKey};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::SystemTime,
};
use tempfile::{NamedTempFile, TempPath};

#[derive(Clone)]
pub(super) struct Target {
    path: PathBuf,
    key: [u8; 32],
    original: FileStamp,
}

// Detect accidental file changes between checking, downloading and the UI
// thread committing a replacement. Authentication is always by signature.
#[derive(Clone, PartialEq)]
struct FileStamp {
    modified: SystemTime,
    size: u64,
}

impl FileStamp {
    fn read(path: &Path) -> Result<Self> {
        let metadata = path.symlink_metadata()?;
        ensure!(metadata.is_file(), "Expected a regular application file.");
        Ok(Self {
            modified: metadata.modified()?,
            size: metadata.len(),
        })
    }
}

impl Target {
    /// Source, development and managed copies only check for available releases.
    pub(super) fn current() -> Option<Self> {
        // A macOS update must replace the signed app bundle as a unit.
        if cfg!(any(debug_assertions, target_os = "macos"))
            || std::env::var_os("CYDERVIS_MANAGED").is_some()
        {
            return None;
        }
        #[cfg(target_os = "linux")]
        if crate::local_data::deb_installed() {
            return None;
        }
        let key = STANDARD
            .decode(option_env!("CYDERVIS_UPDATE_KEY")?.trim())
            .ok()?
            .try_into()
            .ok()?;
        if ["FLATPAK_ID", "SNAP", "APPIMAGE"]
            .iter()
            .any(|var| std::env::var_os(var).is_some())
        {
            return None;
        }
        Self::at(std::env::current_exe().ok()?, key).ok()
    }

    pub(super) fn at(path: PathBuf, key: [u8; 32]) -> Result<Self> {
        Ok(Self {
            original: FileStamp::read(&path)?,
            path,
            key,
        })
    }

    pub(super) fn prepare(&self, package: &Package, progress: &AtomicU64) -> Result<Staged> {
        let mut signature = Vec::new();
        release::download(&package.signature)?
            .take(65)
            .read_to_end(&mut signature)
            .map_err(|_| anyhow::anyhow!("The release signature download was interrupted."))?;
        ensure!(signature.len() == 64, "Invalid release signature.");
        let data = release::download(&package.binary)?;
        self.stage(package, &signature, data, progress)
    }

    fn stage(
        &self,
        package: &Package,
        signature: &[u8],
        mut data: impl Read,
        progress: &AtomicU64,
    ) -> Result<Staged> {
        let parent = self.path.parent().context("No application directory.")?;
        let mut file = NamedTempFile::new_in(parent)
            .context("Cannot write to the application folder. Download the release manually.")?;
        let mut hash = Sha256::new();
        let mut total = 0;
        let mut buf = [0; 64 * 1024];
        loop {
            let n = data
                .read(&mut buf)
                .map_err(|_| anyhow::anyhow!("The update download was interrupted."))?;
            if n == 0 {
                break;
            }
            total += n as u64;
            ensure!(
                total <= package.binary.size,
                "Update exceeds its declared size."
            );
            hash.update(&buf[..n]);
            file.write_all(&buf[..n])
                .context("Could not save the download.")?;
            progress.store(total, Ordering::Relaxed);
        }
        ensure!(
            total == package.binary.size,
            "The update download was incomplete."
        );
        let message = format!(
            "{}\n{}\n",
            package.binary.name,
            STANDARD.encode(hash.finalize())
        );
        UnparsedPublicKey::new(&ED25519, self.key)
            .verify(message.as_bytes(), signature)
            .map_err(|_| {
                anyhow::anyhow!(
                    "Signature verification failed. The installed app was left unchanged."
                )
            })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // Never propagate special permission bits or add write access.
            let mode = self.path.metadata()?.permissions().mode() & 0o777;
            file.as_file()
                .set_permissions(fs::Permissions::from_mode(mode))?;
        }
        file.as_file().sync_all()?;
        let file = file.into_temp_path();
        Ok(Staged {
            target: self.clone(),
            verified: FileStamp::read(&file)?,
            file,
        })
    }
}

pub(super) struct Staged {
    target: Target,
    file: TempPath,
    verified: FileStamp,
}

impl Staged {
    // Commit on the UI thread after the transfer, so closing the app normally
    // cannot interrupt a Windows rename. Keep network and hashing off this thread.
    pub(super) fn install(self) -> Result<PathBuf> {
        let target = &self.target.path;
        let installed = File::open(target)?;
        installed
            .try_lock()
            .context("Another window is updating CyderVis.")?;
        ensure!(
            FileStamp::read(target)? == self.target.original,
            "This installation changed while CyderVis was running. Reopen it before updating."
        );
        ensure!(
            FileStamp::read(&self.file)? == self.verified,
            "The download changed after verification. Download the update again."
        );
        replace(self.file, target)
            .context("Could not replace CyderVis. Check folder permissions and try again.")?;
        Ok(self.target.path)
    }
}

#[cfg(not(windows))]
fn replace(file: TempPath, target: &Path) -> Result<()> {
    file.persist(target)?;
    Ok(())
}

#[cfg(windows)]
fn replace(file: TempPath, target: &Path) -> Result<()> {
    // Windows permits renaming a running program but cannot overwrite it.
    // Keep one previous executable beside this portable installation.
    let backup = target.with_extension("exe.cydervis-previous");
    fs::rename(target, &backup)?;
    if let Err(error) = file.persist_noclobber(target) {
        fs::rename(&backup, target).with_context(|| {
            format!(
                "Restore the previous application from {}.",
                backup.display()
            )
        })?;
        return Err(error.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    fn fixture(dir: &Path) -> (Target, Package, Vec<u8>) {
        let filename = dir.join(if cfg!(windows) {
            "cydervis.exe"
        } else {
            "cydervis"
        });
        fs::write(&filename, b"original executable").unwrap();
        let key = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let target = Target::at(filename, key.public_key().as_ref().try_into().unwrap()).unwrap();
        let package = release::example().package.unwrap();
        let message = format!(
            "{}\n{}\n",
            package.binary.name,
            STANDARD.encode(Sha256::digest(b"new copy"))
        );
        let signature = key.sign(message.as_bytes()).as_ref().to_vec();
        (target, package, signature)
    }

    #[test]
    fn signed_download_replaces_only_the_requested_file_and_retains_execute_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let (target, package, signature) = fixture(dir.path());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&target.path, fs::Permissions::from_mode(0o750)).unwrap();
        }
        let progress = AtomicU64::new(0);
        let staged = target
            .stage(&package, &signature, &b"new copy"[..], &progress)
            .unwrap();
        assert_eq!(progress.load(Ordering::Relaxed), 8);
        assert_eq!(fs::read(&target.path).unwrap(), b"original executable");
        let path = staged.install().unwrap();
        assert_eq!(path, target.path);
        assert_eq!(fs::read(&path).unwrap(), b"new copy");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o750);
        }
        #[cfg(windows)]
        assert_eq!(
            fs::read(path.with_extension("exe.cydervis-previous")).unwrap(),
            b"original executable"
        );
    }

    #[cfg(windows)]
    #[test]
    fn update_renames_a_running_windows_executable_and_keeps_it_alive() {
        use std::process::{Command, Stdio};

        // Run a disposable copy of this test program. Windows marks that
        // file as in use until the child receives the completion byte.
        const CHILD: &str = "CYDERVIS_UPDATER_TEST_CHILD";
        if std::env::var_os(CHILD).is_some() {
            let mut byte = [0];
            std::io::stdin().read_exact(&mut byte).unwrap();
            assert_eq!(byte, [1]);
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (target, package, signature) = fixture(dir.path());
        let size = fs::copy(std::env::current_exe().unwrap(), &target.path).unwrap();
        let target = Target::at(target.path, target.key).unwrap();
        let mut running = Command::new(&target.path)
            .arg("update_renames_a_running_windows_executable_and_keeps_it_alive")
            .env(CHILD, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let installed = target
            .stage(&package, &signature, &b"new copy"[..], &AtomicU64::new(0))
            .unwrap()
            .install();
        assert!(running.try_wait().unwrap().is_none());
        running.stdin.take().unwrap().write_all(&[1]).unwrap();
        assert!(running.wait().unwrap().success());
        let path = installed.unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new copy");
        let backup = path.with_extension("exe.cydervis-previous");
        assert_eq!(backup.metadata().unwrap().len(), size);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn replacing_a_running_portable_app_does_not_end_its_session() {
        use std::process::{Command, Stdio};

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("sh");
        fs::copy("/bin/sh", &path).unwrap();
        let mut running = Command::new(&path)
            .args(["-c", r#"read -r line && printf %s "$line""#])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let key = Ed25519KeyPair::from_seed_unchecked(&[8; 32]).unwrap();
        let target =
            Target::at(path.clone(), key.public_key().as_ref().try_into().unwrap()).unwrap();
        let mut package = release::example().package.unwrap();
        let bytes = b"#!/bin/sh\nprintf updated\n";
        package.binary.size = bytes.len() as u64;
        let message = format!(
            "{}\n{}\n",
            package.binary.name,
            STANDARD.encode(Sha256::digest(bytes))
        );
        let signature = key.sign(message.as_bytes());
        target
            .stage(
                &package,
                signature.as_ref(),
                bytes.as_slice(),
                &AtomicU64::new(0),
            )
            .unwrap()
            .install()
            .unwrap();
        assert!(running.try_wait().unwrap().is_none());
        running
            .stdin
            .take()
            .unwrap()
            .write_all(b"still running\n")
            .unwrap();
        assert_eq!(running.wait_with_output().unwrap().stdout, b"still running");
        assert_eq!(Command::new(path).output().unwrap().stdout, b"updated");
    }

    #[test]
    fn corrupt_truncated_oversized_and_relabelled_packages_leave_no_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let (target, mut package, signature) = fixture(dir.path());
        let progress = AtomicU64::new(0);
        for data in [b"bad copy".as_slice(), b"new", b"new copy extra"] {
            assert!(target.stage(&package, &signature, data, &progress).is_err());
        }
        assert!(
            target
                .stage(&package, &[0; 64], &b"new copy"[..], &progress)
                .is_err()
        );
        package.binary.name = "cydervis-3.0.0-linux-x86_64".to_owned();
        assert!(
            target
                .stage(&package, &signature, &b"new copy"[..], &progress)
                .is_err()
        );
        assert_eq!(fs::read(&target.path).unwrap(), b"original executable");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn busy_installation_is_not_replaced_and_the_stage_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let (target, package, signature) = fixture(dir.path());
        let staged = target
            .stage(&package, &signature, &b"new copy"[..], &AtomicU64::new(0))
            .unwrap();
        let running = File::open(&target.path).unwrap();
        running.try_lock().unwrap();
        assert!(staged.install().is_err());
        drop(running);
        assert_eq!(fs::read(&target.path).unwrap(), b"original executable");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn changed_stage_does_not_replace_the_installed_copy() {
        let dir = tempfile::tempdir().unwrap();
        let (target, package, signature) = fixture(dir.path());
        let staged = target
            .stage(&package, &signature, &b"new copy"[..], &AtomicU64::new(0))
            .unwrap();
        fs::write(&staged.file, b"changed after download").unwrap();
        assert!(staged.install().is_err());
        assert_eq!(fs::read(&target.path).unwrap(), b"original executable");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_second_updater_cannot_overwrite_a_changed_installation() {
        let dir = tempfile::tempdir().unwrap();
        let (target, package, signature) = fixture(dir.path());
        let staged = target
            .stage(&package, &signature, &b"new copy"[..], &AtomicU64::new(0))
            .unwrap();
        fs::write(&target.path, b"more recent version installed").unwrap();
        assert!(staged.install().is_err());
        assert_eq!(
            fs::read(&target.path).unwrap(),
            b"more recent version installed"
        );
    }
}
