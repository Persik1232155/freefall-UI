use serde::Serialize;
use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager};

const MAX_EXPORT: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy)]
enum ExportKind {
    Workspace,
    Output,
    Report,
}

impl ExportKind {
    fn parse(kind: &str) -> Result<Self, &'static str> {
        match kind {
            "workspace" => Ok(Self::Workspace),
            "output" => Ok(Self::Output),
            "report" => Ok(Self::Report),
            _ => Err("Choose a workspace, output or report export."),
        }
    }

    fn parts(self) -> (&'static str, &'static str) {
        match self {
            Self::Workspace => ("Freefall-workspace", "json"),
            Self::Output => ("Freefall-output", "txt"),
            Self::Report => ("Freefall-report", "md"),
        }
    }

    fn validate(self, content: &str) -> Result<(), &'static str> {
        if content.len() > MAX_EXPORT {
            return Err("The export exceeds the 8 MiB limit.");
        }
        if content.trim().is_empty() {
            return Err("There is nothing to export.");
        }
        if matches!(self, Self::Workspace)
            && !serde_json::from_str::<serde_json::Value>(content).is_ok_and(|value| value.is_object())
        {
            return Err("Workspace data is not a valid JSON object.");
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    filename: String,
    display_path: String,
}

#[cfg(any(unix, windows))]
fn export_file(dir: &Path, kind: ExportKind, content: &str, stamp: u128) -> Result<ExportResult, &'static str> {
    #[cfg(unix)]
    use std::os::unix::fs::OpenOptionsExt;

    kind.validate(content)?;
    if !dir.is_dir() {
        return Err("The Downloads folder is unavailable.");
    }

    let (base, extension) = kind.parts();
    for suffix in 0..100u32 {
        let filename = format!("{base}-{stamp}-{suffix:02}.{extension}");
        let path = dir.join(&filename);
        #[cfg(unix)]
        let opened = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path);
        #[cfg(windows)]
        let opened = crate::windows_platform::create_private(&path);
        let mut file = match opened {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(_) => return Err("Freefall could not create a private file in Downloads."),
        };
        if file.write_all(content.as_bytes()).and_then(|_| file.sync_all()).is_err() {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err("Freefall could not finish writing the export.");
        }
        return Ok(ExportResult {
            filename,
            display_path: path.to_string_lossy().into_owned(),
        });
    }
    Err("Freefall could not choose a unique export filename. Retry in a moment.")
}

#[cfg(not(any(unix, windows)))]
fn export_file(_: &Path, _: ExportKind, _: &str, _: u128) -> Result<ExportResult, &'static str> {
    Err("Private export is not supported on this platform.")
}

#[tauri::command]
pub async fn export_local_file(app: AppHandle, kind: String, content: String) -> Result<ExportResult, String> {
    let kind = ExportKind::parse(&kind).map_err(str::to_owned)?;
    let dir = app.path().download_dir().map_err(|_| "The Downloads folder is unavailable.".to_owned())?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_| "Could not create an export timestamp.".to_owned())?.as_nanos();
    tauri::async_runtime::spawn_blocking(move || export_file(&dir, kind, &content, stamp).map_err(str::to_owned))
        .await.map_err(|_| "The export did not complete.".to_owned())?
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            let unique = rand::random::<u128>();
            let dir = std::env::temp_dir().join(format!("freefall-export-test-{unique:032x}"));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn private_file_never_overwrites_or_follows_existing_symlink() {
        let dir = TempDir::new();
        let other = TempDir::new();
        let target = other.0.join("file");
        fs::write(&target, b"untouched").unwrap();
        symlink(&target, dir.0.join("Freefall-output-123-00.txt")).unwrap();
        let first = export_file(&dir.0, ExportKind::Output, "selected text", 123).unwrap();
        assert_eq!(first.filename, "Freefall-output-123-01.txt");
        let second = export_file(&dir.0, ExportKind::Output, "another text", 123).unwrap();
        assert_eq!(second.filename, "Freefall-output-123-02.txt");
        assert_eq!(fs::read(&target).unwrap(), b"untouched");
        assert_eq!(fs::read(dir.0.join(&first.filename)).unwrap(), b"selected text");
        assert_eq!(fs::metadata(dir.0.join(first.filename)).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn fixed_types_and_payload_validation() {
        let dir = TempDir::new();
        assert!(ExportKind::parse("../output").is_err());
        assert!(export_file(&dir.0, ExportKind::Workspace, "not json", 1).is_err());
        assert!(export_file(&dir.0, ExportKind::Output, " ", 1).is_err());
        assert!(export_file(&dir.0, ExportKind::Report, &"é".repeat(MAX_EXPORT / 2 + 1), 1).is_err());
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
        let result = export_file(&dir.0, ExportKind::Workspace, "{\"version\":1}", 1).unwrap();
        assert_eq!(result.filename, "Freefall-workspace-1-00.json");
        assert_eq!(fs::read(dir.0.join(result.filename)).unwrap(), b"{\"version\":1}");
    }
}
