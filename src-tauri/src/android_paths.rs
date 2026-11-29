//! App-private Android storage, initialized by Tauri before constructing AppState.
use std::{fs, io, path::{Path, PathBuf}, sync::OnceLock};
use std::os::unix::fs::{MetadataExt, PermissionsExt};

static ROOT: OnceLock<PathBuf> = OnceLock::new();

pub fn initialize(data_dir: PathBuf) -> io::Result<()> {
    if !data_dir.is_absolute() {
        return Err(io::Error::other("Android app data directory must be absolute"));
    }
    fs::create_dir_all(&data_dir)?;
    let root = data_dir.join("xjaus");
    fs::create_dir_all(&root)?;
    let meta = fs::symlink_metadata(&root)?;
    let parent = fs::metadata(&data_dir)?;
    if !meta.is_dir() || meta.uid() != parent.uid() {
        return Err(io::Error::other("Unsafe Android app storage"));
    }
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
    if ROOT.get().is_some_and(|existing| existing == &root) {
        return Ok(());
    }
    ROOT.set(root).map_err(|_| io::Error::other("Android app storage already initialized"))
}

pub fn root() -> Result<&'static Path, String> {
    ROOT.get().map(PathBuf::as_path).ok_or_else(|| "Android app storage not initialized".into())
}
