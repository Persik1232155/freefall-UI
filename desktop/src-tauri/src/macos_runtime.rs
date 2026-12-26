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
    owner_pipe_test()?;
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

pub fn owned_opencode(args: &[String]) -> i32 {
    use std::{io::{Read,Write}, sync::mpsc,time::Duration};
    let [binary,port] = args else { return 64; };
    if !crate::providers::trusted_codex(&PathBuf::from(binary)) || port.parse::<u16>().ok().filter(|n|*n>=1024).is_none() { return 64; }
    let pid=unsafe{libc::getpid()};
    if pid<=1 || unsafe{libc::getpgid(pid)}!=pid || unsafe{libc::getppid()}<=1 { return 64; }
    let (closed_tx,closed_rx)=mpsc::channel();
    std::thread::spawn(move||{let mut byte=[0u8;1];let _=std::io::stdin().read(&mut byte);let _=closed_tx.send(());});
    if closed_rx.try_recv().is_ok(){return 130;}
    let Ok(mut child)=Command::new(binary).args(["serve","--hostname","127.0.0.1","--port",port,"--log-level","none"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else{return 1;};
    if writeln!(std::io::stdout(),"{}",child.id()).and_then(|_|std::io::stdout().flush()).is_ok(){
        loop{match closed_rx.recv_timeout(Duration::from_millis(100)){Ok(())|Err(mpsc::RecvTimeoutError::Disconnected)=>break,Err(mpsc::RecvTimeoutError::Timeout)=>if !matches!(child.try_wait(),Ok(None)){break;}}}
    }
    if matches!(child.try_wait(),Ok(None)){
        unsafe{libc::kill(child.id() as i32,libc::SIGTERM);}
        let until=std::time::Instant::now()+Duration::from_millis(450);
        while matches!(child.try_wait(),Ok(None))&&std::time::Instant::now()<until{std::thread::sleep(Duration::from_millis(15));}
    }
    if matches!(child.try_wait(),Ok(None)){let _=child.kill();let _=child.wait();}
    unsafe{libc::kill(-pid,libc::SIGKILL);}
    1
}

pub fn child_pid(child:&mut std::process::Child)->Result<u32,String>{
    use std::{io::{BufRead,BufReader,Read},sync::mpsc,time::Duration};
    let output=child.stdout.take().ok_or("OpenCode owner process has no readiness pipe.")?;
    let (tx,rx)=mpsc::sync_channel(1);
    std::thread::spawn(move||{let mut bytes=Vec::new();let _=BufReader::new(output.take(16)).read_until(b'\n',&mut bytes);let pid=std::str::from_utf8(&bytes).ok().and_then(|s|s.strip_suffix('\n')).and_then(|s|s.parse::<u32>().ok());let _=tx.send(pid);});
    let pid=rx.recv_timeout(Duration::from_secs(5)).ok().flatten().filter(|p|*p>1&&*p!=child.id()).ok_or("OpenCode owner process did not report its child.")?;
    if unsafe{libc::getpgid(pid as i32)}!=child.id() as i32{return Err("OpenCode child is not owned by its private process group.".into());}
    Ok(pid)
}

fn owner_pipe_test()->Result<(),String>{
    use std::{fs,io::{Read,Write},os::unix::{fs::{DirBuilderExt,OpenOptionsExt},process::CommandExt},time::{Duration,Instant}};
    struct Temp(PathBuf);
    impl Drop for Temp{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    let mut random=[0u8;16];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut random)).map_err(|_|"Owner pipe self-test could not create identity.")?;
    let random:String=random.iter().map(|b|format!("{b:02x}")).collect();
    let path=PathBuf::from(format!("/private/tmp/freefall-owner-fixture-{random}"));
    fs::DirBuilder::new().mode(0o700).create(&path).map_err(|_|"Owner pipe self-test could not create a private fixture.")?;
    let root=Temp(path);
    let fixture=root.0.join("fixture");
    let mut f=fs::OpenOptions::new().create_new(true).write(true).mode(0o700).open(&fixture).map_err(|_|"Owner pipe self-test could not create fixture executable.")?;
    f.write_all(b"#!/bin/sh\nexec /bin/sleep 60\n").map_err(|_|"Owner pipe self-test could not write fixture executable.")?;drop(f);
    let mut child=Command::new(std::env::current_exe().map_err(|_|"Owner pipe self-test could not locate app.")?).arg("--desktop-opencode-owner").arg(&fixture).arg("61234").env_clear().env("PATH","/usr/bin:/bin").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).process_group(0).spawn().map_err(|_|"Owner pipe self-test could not launch fixture.")?;
    let pid=match child_pid(&mut child){Ok(pid)=>pid,Err(e)=>{drop(child.stdin.take());unsafe{libc::kill(-(child.id() as i32),libc::SIGKILL);}let _=child.wait();return Err(e);}};
    if unsafe{libc::kill(pid as i32,0)}!=0{drop(child.stdin.take());unsafe{libc::kill(-(child.id() as i32),libc::SIGKILL);}let _=child.wait();return Err("Owner pipe self-test child did not remain alive.".into());}
    drop(child.stdin.take());let until=Instant::now()+Duration::from_secs(5);
    while Instant::now()<until{if !matches!(child.try_wait(),Ok(None))&&unsafe{libc::kill(pid as i32,0)}!=0{return Ok(());}std::thread::sleep(Duration::from_millis(25));}
    if matches!(child.try_wait(),Ok(None)){unsafe{libc::kill(-(child.id() as i32),libc::SIGKILL);}let _=child.wait();}
    Err("Owner pipe self-test did not confirm owned child cleanup.".into())
}
