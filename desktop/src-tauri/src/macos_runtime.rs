use std::{path::PathBuf, process::{Command, Stdio}};

pub fn bundle_root() -> Result<PathBuf, String> {
    let executable = std::env::current_exe().map_err(|_| "Could not locate Freefall Desktop.")?;
    let bundle = executable.parent().and_then(|p| p.parent()).and_then(|p| p.parent())
        .ok_or("Freefall Desktop must be opened from its installed app bundle.")?;
    if bundle.extension().and_then(|x| x.to_str()) != Some("app") {
        return Err("Freefall Desktop must be opened from its installed app bundle.".into());
    }
    bundle.canonicalize().map_err(|_| "Could not locate the installed app bundle.".into())
}

fn bundled_file(relative: &str) -> Result<PathBuf, String> {
    let bundle = bundle_root()?;
    let path = bundle.join(relative).canonicalize().map_err(|_| "A bundled Freefall dependency is missing. Reinstall this build.")?;
    if !path.starts_with(&bundle) || !path.is_file() {
        return Err("A bundled Freefall dependency is invalid. Reinstall this build.".into());
    }
    Ok(path)
}

pub fn executor_path() -> Result<PathBuf, String> {
    bundled_file("Contents/Helpers/Freefall Executor.app/Contents/MacOS/FreefallExecutor")
}

pub fn python_path() -> Result<PathBuf, String> {
    bundled_file("Contents/Resources/brain/python/bin/python3")
}

pub fn verify_bundle() -> Result<(), String> {
    executor_path()?;
    python_path()?;
    let result = Command::new("/usr/bin/codesign")
        .args(["--verify", "--strict", "--deep", "--all-architectures"])
        .arg(bundle_root()?)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .status().map_err(|_| "Could not verify Freefall Desktop's bundle signature.")?;
    if !result.success() { return Err("The app signature or bundled resources could not be verified. Reinstall a verified build.".into()); }
    Ok(())
}

pub fn preflight() -> Result<(), String> {
    verify_bundle()?;
    let result = Command::new(executor_path()?).arg("--desktop-preflight")
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .status().map_err(|_| "Could not open the native Freefall startup check.")?;
    if !result.success() { return Err("The native Freefall startup check did not pass.".into()); }
    Ok(())
}

pub fn self_test() -> Result<(), String> {
    preflight()?;
    let result = Command::new(executor_path()?).arg("--desktop-native-test")
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .status().map_err(|_| "Could not run native Freefall metadata checks.")?;
    if !result.success() { return Err("Native Freefall metadata checks failed.".into()); }
    Ok(())
}

pub fn show_startup_error(message: &str) {
    use std::{ffi::c_void, ptr::null};
    type CFRef = *const c_void;
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithBytes(allocator: CFRef, bytes: *const u8, count: isize,
                                   encoding: u32, external: u8) -> CFRef;
        fn CFRelease(value: CFRef);
        fn CFUserNotificationDisplayAlert(timeout: f64, flags: usize, icon: CFRef,
            sound: CFRef, localization: CFRef, header: CFRef, message: CFRef,
            default_button: CFRef, alternate: CFRef, other: CFRef,
            response: *mut usize) -> i32;
    }
    unsafe {
        let title = "Freefall cannot start";
        let title = CFStringCreateWithBytes(null(), title.as_ptr(), title.len() as isize, 0x08000100, 0);
        let body = CFStringCreateWithBytes(null(), message.as_ptr(), message.len() as isize, 0x08000100, 0);
        if !title.is_null() && !body.is_null() {
            let mut response = 0usize;
            let _ = CFUserNotificationDisplayAlert(0.0, 2, null(), null(), null(),
                title, body, null(), null(), null(), &mut response);
        }
        if !title.is_null() { CFRelease(title); }
        if !body.is_null() { CFRelease(body); }
    }
}
