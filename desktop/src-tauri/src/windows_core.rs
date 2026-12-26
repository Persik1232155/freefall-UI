use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

const TREE_SHA: &str = include_str!("../resources/core/WINDOWS-CORE-SHA256");
const PROVENANCE: &str = include_str!("../resources/core/CORE-BUILD.txt");
const MAX_FILE_COUNT: usize = 2545;
pub const CLIENT: &str = "client/bin/freefall-windows.exe";
pub const PYTHON: &str = "runtime/brain/python/python.exe";
fn tree_identity() -> Result<&'static str, String> {
    let sha=TREE_SHA.trim();
    if sha.len()!=64||!sha.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'a'..=b'f')){return Err("Invalid Windows runtime manifest.".into())}
    Ok(sha)
}

pub fn resource_relative()->Result<PathBuf,String>{
    let leaf=format!("windows-{}",&tree_identity()?[..20]);
    if PROVENANCE.lines().find_map(|line|line.strip_prefix("Windows core resource: "))!=Some(leaf.as_str()){return Err("Invalid Windows runtime manifest.".into())}
    Ok(PathBuf::from("resources").join("core").join(leaf))
}

pub fn verify_installed()->Result<(),String>{
    let exe=std::env::current_exe().map_err(|_|"Windows runtime layout is invalid.")?;
    let parent=exe.parent().ok_or("Windows runtime layout is invalid.")?;
    verify(&parent.join(resource_relative()?))
}

pub fn integrity_reason(message:&str)->&'static str{
    match message {
        "Windows runtime contains a reparse point."=>"runtime_reparse",
        "Windows runtime contains unexpected files."|"Windows runtime contains an unexpected path."=>"runtime_unexpected_files",
        "Windows runtime file count mismatch. Reinstall this build."|"Windows runtime contains a missing path."=>"runtime_file_count",
        "Windows runtime integrity check failed. Reinstall this build."=>"runtime_hash_mismatch",
        "Windows runtime is missing or inaccessible."|"Windows runtime is inaccessible."|"Cannot enumerate Windows runtime."|"Cannot enumerate runtime entry."|"Cannot read Windows runtime."=>"runtime_inaccessible",
        "Invalid Windows runtime manifest."=>"runtime_manifest_invalid",
        "Windows runtime changed during integrity verification."=>"runtime_changed",
        "Windows runtime folder is invalid."|"Windows runtime layout is invalid."|"Invalid runtime path."|"Invalid runtime filename."=>"runtime_layout_invalid",
        _=>"runtime_integrity",
    }
}

pub fn installed_verification_exit()->i32 {
    match verify_installed() {
        Ok(())=>0,
        Err(message)=>match integrity_reason(&message) {
            "runtime_reparse"=>11,
            "runtime_unexpected_files"=>12,
            "runtime_file_count"=>13,
            "runtime_hash_mismatch"=>14,
            "runtime_inaccessible"=>15,
            "runtime_manifest_invalid"=>16,
            "runtime_changed"=>17,
            "runtime_layout_invalid"=>18,
            _=>19,
        }
    }
}

fn safe_metadata(path: &Path) -> Result<fs::Metadata, String> {
    let metadata = fs::symlink_metadata(path).map_err(|e| if e.kind()==std::io::ErrorKind::NotFound{"Windows runtime contains a missing path."}else{"Windows runtime is inaccessible."})?;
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
    if format!("{:x}", tree.finalize()) != tree_identity()? {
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
    fn exact_integrity_reasons_are_bounded(){
        assert_eq!(integrity_reason("Windows runtime contains unexpected files."),"runtime_unexpected_files");
        assert_eq!(integrity_reason("Windows runtime file count mismatch. Reinstall this build."),"runtime_file_count");
        assert_eq!(integrity_reason("Windows runtime integrity check failed. Reinstall this build."),"runtime_hash_mismatch");
        assert_eq!(integrity_reason("Windows runtime contains a reparse point."),"runtime_reparse");
        assert_eq!(integrity_reason("arbitrary private path"),"runtime_integrity");
    }
    #[test]
    #[cfg(windows)]
    fn bundled_windows_runtime_integrity() {
        verify(&Path::new(env!("CARGO_MANIFEST_DIR")).join(resource_relative().unwrap())).unwrap();
    }
}
