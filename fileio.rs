// File reading and writing shared by both editions, so they can't drift apart.
use std::io::{self, Write as _};
use std::path::Path;

/// Read a file as UTF-8, falling back to Latin-1 (ISO-8859-1) so legacy
/// files don't silently open as an empty document.
pub fn read_text(p: &Path) -> io::Result<(String, &'static str)> {
    let bytes = std::fs::read(p)?;
    match String::from_utf8(bytes) {
        Ok(s) => Ok((s, "UTF-8")),
        Err(e) => Ok((e.into_bytes().iter().map(|&b| b as char).collect(), "Latin-1")),
    }
}

/// Save without ever leaving a half-written file: write a temporary file next
/// to the target and rename it into place.
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    // write through symlinks instead of replacing the link with a regular file
    let target = match std::fs::canonicalize(path) {
        Ok(p) => p,
        // new file, or a dangling link: a plain write does the right thing
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if std::fs::symlink_metadata(path).is_ok() {
                return std::fs::write(path, data);
            }
            path.to_path_buf()
        }
        Err(e) => return Err(e),
    };
    let meta = std::fs::metadata(&target).ok();
    if let Some(m) = &meta {
        // renaming would silently replace a read-only file, or a device/pipe
        if !m.is_file() {
            return std::fs::write(&target, data);
        }
        if m.permissions().readonly() {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "file is read-only"));
        }
    }
    let dir = match target.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(".{name}.oxpad-save-{}", std::process::id()));
    let mut file = match std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
        Ok(f) => f,
        // the directory is not writable but the file may be: save in place
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied && meta.is_some() => {
            return std::fs::write(&target, data);
        }
        Err(e) => return Err(e),
    };
    let result = (|| {
        // permissions first, so private content is never briefly world-readable
        if let Some(m) = &meta {
            file.set_permissions(m.permissions())?;
        }
        file.write_all(data)?;
        file.sync_all()?;
        std::fs::rename(&tmp, &target)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("oxpad-fileio-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn replaces_content_and_leaves_no_temp_file() {
        let d = dir("replace");
        let f = d.join("a.txt");
        write_atomic(&f, b"one").unwrap();
        write_atomic(&f, b"two").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        std::fs::remove_dir_all(d).ok();
    }

    #[cfg(unix)]
    #[test]
    fn keeps_permissions_and_symlinks_and_respects_read_only() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir("unix");
        let (f, link) = (d.join("a.txt"), d.join("link.txt"));
        std::fs::write(&f, "old").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(&f, &link).unwrap();
        write_atomic(&link, b"new").unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(&f).unwrap(), b"new");
        assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o400)).unwrap();
        assert!(write_atomic(&f, b"nope").is_err());
        assert_eq!(std::fs::read(&f).unwrap(), b"new");
        std::fs::remove_dir_all(d).ok();
    }
}
