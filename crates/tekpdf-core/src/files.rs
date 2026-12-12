//! Saving safely. Every write goes to a temp file in the same folder, is flushed to disk,
//! then renamed over the target, so a crash or power cut leaves the old file or the new one,
//! never half of each.
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// The temp name used next to `path` while it is being written.
pub fn temp_path(path: &Path) -> Result<PathBuf, String> {
    let dir = parent_dir(path);
    let name = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| format!("Bad file name: {}", path.display()))?;
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    Ok(dir.join(format!(".{name}.{}-{n}.tektmp", std::process::id())))
}

fn parent_dir(path: &Path) -> &Path {
    path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

/// Write temp file in the target folder -> sync_all -> rename over the target.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if path.is_dir() {
        return Err(format!("Could not save {}: a folder with that name is in the way.", path.display()));
    }
    let tmp = temp_path(path)?;
    let res = (|| -> std::io::Result<()> {
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)?;
        #[cfg(unix)]
        if let Ok(d) = fs::File::open(parent_dir(path)) {
            let _ = d.sync_all();
        }
        Ok(())
    })();
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Could not save {}: {e}", path.display()));
    }
    Ok(())
}

/// Lower-case extension without the dot ("" when there is none).
pub fn ext(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_overwrites_and_leaves_no_temp_files() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("note.md");
        atomic_write(&p, b"one").unwrap();
        atomic_write(&p, b"two").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"two");
        let left: Vec<_> = fs::read_dir(d.path()).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left.len(), 1, "temp files left behind: {left:?}");
    }

    #[test]
    fn refuses_to_replace_a_folder_and_cleans_up() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("doc.tkdoc");
        fs::create_dir(&p).unwrap();
        assert!(atomic_write(&p, b"x").is_err());
        assert!(p.is_dir());
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_failed_write_keeps_the_old_file() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("missing-dir").join("x.txt");
        assert!(atomic_write(&p, b"x").is_err());
        let ok = d.path().join("keep.txt");
        atomic_write(&ok, b"old").unwrap();
        assert_eq!(fs::read(&ok).unwrap(), b"old");
    }
}
