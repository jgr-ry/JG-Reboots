//! Small file helpers shared by the stores.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

/// Writes `data` to `path` without ever leaving a half-written file: the bytes go to a
/// temporary file next to it, are flushed to disk, and only then replace the original.
pub fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = tmp_path(path);
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

fn tmp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".tmp");
    path.with_file_name(name)
}

/// Moves a file that could not be read aside (`name.corrupt-<n>`) instead of overwriting
/// it, so a bad file is never lost silently. Returns where it went.
pub fn quarantine(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_string_lossy().to_string();
    for n in 1..1000 {
        let dest = path.with_file_name(format!("{name}.corrupt-{n}"));
        if !dest.exists() {
            return fs::rename(path, &dest).ok().map(|_| dest);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_and_leaves_no_temp() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a").join("x.json");
        write_atomic(&p, b"one").unwrap();
        write_atomic(&p, b"two").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"two");
        assert!(!tmp_path(&p).exists());
    }

    #[test]
    fn quarantine_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("p.json");
        fs::write(&p, "bad1").unwrap();
        let a = quarantine(&p).unwrap();
        fs::write(&p, "bad2").unwrap();
        let b = quarantine(&p).unwrap();
        assert_ne!(a, b);
        assert_eq!(fs::read_to_string(a).unwrap(), "bad1");
        assert_eq!(fs::read_to_string(b).unwrap(), "bad2");
    }
}
