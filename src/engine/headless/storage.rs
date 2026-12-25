//! Only finalized segments owned by this recorder may be rotated. Incomplete
//! segments and protected incidents count against the same byte budget.
use super::Result;
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};
const ACTIVE: &str = ".writing";
const COMPLETE: &str = ".complete";
const OWNER: &[u8] = b"CyderVis recorder segment v1\n";
pub(super) struct Storage {
    _lock: File,
    continuous: PathBuf,
    pub incidents: PathBuf,
    quota: u64,
}

fn folder(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    if fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(io::Error::other(
            "Recording subdirectories must not be symlinks.",
        ));
    }
    Ok(())
}
fn files(path: &Path) -> io::Result<(u64, Vec<PathBuf>)> {
    let mut size = 0;
    let mut paths = Vec::new();
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            return Err(io::Error::other(format!(
                "Unexpected non-file in {}",
                path.display()
            )));
        }
        size += entry.metadata()?.len();
        paths.push(entry.path());
    }
    Ok((size, paths))
}
fn owned(name: &str) -> bool {
    let Some(tail) = name.strip_prefix("cydervis-") else {
        return false;
    };
    let mut parts = tail.splitn(3, '-');
    parts.next().is_some_and(|s| s.parse::<u128>().is_ok())
        && parts.next().is_some_and(|s| s.parse::<u32>().is_ok())
        && matches!(
            parts.next(),
            Some(
                "raw.mf4"
                    | "raw.csv"
                    | "decoded.mf4"
                    | "decoded.csv"
                    | "raw.capture.jsonl"
                    | "decoded.capture.jsonl"
                    | "raw.events.csv"
                    | "decoded.events.csv"
            )
        )
}
impl Storage {
    pub fn open(base: &Path, quota: u64) -> Result<Self> {
        let continuous = base.join("cydervis-continuous");
        let incidents = base.join("cydervis-protected");
        folder(&continuous)?;
        folder(&incidents)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(base.join(".cydervis.lock"))?;
        lock.try_lock()
            .map_err(|_| "Output folder is already in use by a recorder.")?;
        let s = Self {
            _lock: lock,
            continuous,
            incidents,
            quota,
        };
        s.check(None, true)?;
        Ok(s)
    }
    pub fn begin(&self) -> Result<PathBuf> {
        let path = tempfile::Builder::new()
            .prefix("segment-")
            .tempdir_in(&self.continuous)?
            .keep();
        use std::io::Write;
        let mut marker = File::create_new(path.join(ACTIVE))?;
        marker.write_all(OWNER)?;
        marker.sync_all()?;
        Ok(path)
    }
    pub fn finish(&self, path: &Path) -> Result<()> {
        fs::rename(path.join(ACTIVE), path.join(COMPLETE))?;
        eprintln!("Finalized {}", path.display());
        self.check(Some(path), false)?;
        Ok(())
    }
    pub fn check(&self, current: Option<&Path>, startup: bool) -> Result<u64> {
        let (mut total, protected) = files(&self.incidents)?;
        if startup {
            for path in protected
                .iter()
                .filter(|p| p.extension().is_some_and(|s| s == "mf4"))
            {
                if crate::incident::Info::read(path).is_none_or(|i| !i.complete) {
                    eprintln!("Incomplete protected incident · {}", path.display());
                }
            }
        }
        if total >= self.quota {
            return Err(format!("Storage quota exhausted by {total} bytes of protected incidents. Archive clips or increase the quota.").into());
        }
        let mut eligible = Vec::new();
        let mut active = 0;
        for entry in fs::read_dir(&self.continuous)? {
            let item = entry?;
            if !item.file_type()?.is_dir()
                || !item.file_name().to_string_lossy().starts_with("segment-")
            {
                return Err("Use a dedicated output folder for the recorder.".into());
            }
            let path = item.path();
            let (size, paths) = files(&path)?;
            total += size;
            if Some(path.as_path()) == current {
                active = size;
                continue;
            }
            if !paths.contains(&path.join(COMPLETE)) {
                if startup {
                    eprintln!("Incomplete segment preserved · {}", path.display());
                }
                continue;
            }
            if path.join(COMPLETE).metadata()?.len() == OWNER.len() as u64
                && fs::read(path.join(COMPLETE))? == OWNER
                && paths.iter().all(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n == COMPLETE || owned(n))
                })
            {
                eligible.push((
                    path.join(COMPLETE).metadata()?.modified()?,
                    path,
                    size,
                    paths,
                ));
            }
        }
        if total > self.quota {
            eligible.sort();
            for (_, dir, size, paths) in eligible {
                for p in paths {
                    fs::remove_file(p)?;
                }
                fs::remove_dir(&dir)?;
                total -= size;
                eprintln!("Rotated {} · {size} bytes", dir.display());
                if total <= self.quota {
                    break;
                }
            }
        }
        if total > self.quota {
            return Err(format!("Storage quota exceeded ({total} bytes). Preserve protected and unfinished files. Reduce segment size or increase the quota.").into());
        }
        Ok(active)
    }
}
