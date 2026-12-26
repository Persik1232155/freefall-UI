use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

const TREE_SHA: &str = include_str!("../resources/core/WINDOWS-CORE-SHA256");
const PROVENANCE: &str = include_str!("../resources/core/CORE-BUILD.txt");
const MAX_FILE_COUNT: usize = 2545;
pub const CLIENT: &str = "client/bin/freefall-windows.exe";
pub const PYTHON: &str = "runtime/brain/python/python.exe";
pub const RESOURCE: &str = "resources/core/windows";

fn safe_metadata(path: &Path) -> Result<fs::Metadata, String> {
    let metadata = fs::symlink_metadata(path).map_err(|_| "Windows runtime is missing or inaccessible.")?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & REPARSE_POINT != 0 {
            return Err("Windows runtime contains a reparse point.".into());
        }
    }
    if metadata.file_type().is_symlink() || !(metadata.is_file() || metadata.is_dir()) {
        return Err("Windows runtime contains an unexpected path.".into());
    }
    Ok(metadata)
}

fn files(root: &Path, path: &Path, paths: &mut Vec<(String, PathBuf)>, file_count: usize) -> Result<(), String> {
    let meta = safe_metadata(path)?;
    if meta.is_file() {
        let relative = path.strip_prefix(root).map_err(|_| "Invalid runtime path.")?;
        let name = relative.components().map(|p| p.as_os_str().to_str().ok_or("Invalid runtime filename.")).collect::<Result<Vec<_>, _>>()?.join("/");
        paths.push((name, path.to_owned()));
        if paths.len() > file_count { return Err("Windows runtime contains unexpected files.".into()); }
    } else {
        for entry in fs::read_dir(path).map_err(|_| "Cannot enumerate Windows runtime.")? {
            files(root, &entry.map_err(|_| "Cannot enumerate runtime entry.")?.path(), paths, file_count)?;
        }
    }
    Ok(())
}

pub fn verify(root: &Path) -> Result<(), String> {
    if !safe_metadata(root)?.is_dir() {
        return Err("Windows runtime folder is invalid.".into());
    }
    let file_count = PROVENANCE.lines().find_map(|line| line.strip_prefix("Windows core files: ")).and_then(|value| value.parse::<usize>().ok()).filter(|count| *count > 0 && *count <= MAX_FILE_COUNT).ok_or("Invalid Windows runtime manifest.")?;
    let mut paths = Vec::new();
    files(root, root, &mut paths, file_count)?;
    if paths.len() != file_count { return Err("Windows runtime file count mismatch. Reinstall this build.".into()); }
    paths.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let mut tree = Sha256::new();
    let mut buffer = [0u8; 65536];
    for (name, path) in paths {
        let metadata = safe_metadata(&path)?;
        let mut file = File::open(&path).map_err(|_| "Cannot read Windows runtime.")?;
        let mut sha = Sha256::new();
        let mut size = 0u64;
        loop {
            let n = file.read(&mut buffer).map_err(|_| "Cannot read Windows runtime.")?;
            if n == 0 { break; }
            size += n as u64;
            sha.update(&buffer[..n]);
        }
        if size != metadata.len() { return Err("Windows runtime changed during integrity verification.".into()); }
        tree.update((name.len() as u32).to_be_bytes());
        tree.update(name.as_bytes());
        tree.update(size.to_be_bytes());
        tree.update(sha.finalize());
    }
    if format!("{:x}", tree.finalize()) != TREE_SHA.trim() {
        return Err("Windows runtime integrity check failed. Reinstall this build.".into());
    }
    if !root.join(CLIENT).is_file() || !root.join(PYTHON).is_file() || root.join("client/brain").exists() {
        return Err("Windows runtime layout is invalid.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(windows)]
    fn bundled_windows_runtime_integrity() {
        verify(&Path::new(env!("CARGO_MANIFEST_DIR")).join(RESOURCE)).unwrap();
    }
}
