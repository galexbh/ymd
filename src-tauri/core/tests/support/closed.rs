use std::path::{Path, PathBuf};

/// A folder that takes no new files, until this goes: what is in it can be read and deleted then.
pub struct Closed(PathBuf);

impl Closed {
    pub fn new(folder: &Path) -> Self {
        lock(folder, true);
        let closed = Self(folder.to_path_buf());
        let trial = folder.join("trial");
        assert!(std::fs::write(trial, "").is_err(), "it takes files");
        closed
    }
}

impl Drop for Closed {
    fn drop(&mut self) {
        lock(&self.0, false);
    }
}

#[cfg(unix)]
fn lock(folder: &Path, closed: bool) {
    use std::os::unix::fs::PermissionsExt;
    let mode = if closed { 0o555 } else { 0o755 };
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// The read-only mark of a folder says nothing in Windows: its permissions do.
#[cfg(windows)]
fn lock(folder: &Path, closed: bool) {
    // Everybody, in any language, and creating a file.
    let change = match closed {
        true => ["/deny", "*S-1-1-0:(WD)"],
        false => ["/remove:d", "*S-1-1-0"],
    };
    let mut icacls = std::process::Command::new("icacls");
    let done = icacls.arg(folder).args(change).output().unwrap();
    assert!(done.status.success(), "{done:?}");
}
