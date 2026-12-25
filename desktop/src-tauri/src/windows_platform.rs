use std::{fs::File, io, mem::{size_of, zeroed}, os::windows::{ffi::OsStrExt, io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle}}, path::Path, ptr::{null, null_mut}, sync::OnceLock};
use windows_sys::Win32::{
    Foundation::{GetHandleInformation, LocalFree, SetHandleInformation, GENERIC_WRITE, INVALID_HANDLE_VALUE, HANDLE, HANDLE_FLAG_INHERIT},
    Security::{Authorization::{ConvertSidToStringSidW, ConvertStringSidToSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SE_FILE_OBJECT}, EqualSid, GetAce, GetSecurityDescriptorControl, GetSecurityDescriptorDacl, GetSecurityDescriptorOwner, GetTokenInformation, IsValidAcl, ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SE_DACL_PROTECTED, TOKEN_QUERY, TOKEN_USER, TokenUser},
    Storage::FileSystem::{CreateFileW, CreateDirectoryW, CREATE_NEW, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_SHARE_DELETE, READ_CONTROL},
    System::{JobObjects::{AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, SetInformationJobObject, JobObjectExtendedLimitInformation, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE}, Threading::{GetCurrentProcess, OpenProcessToken, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION}},
};

pub struct Job(OwnedHandle);

impl Job {
    pub fn new() -> io::Result<Self> {
        unsafe {
            let handle = CreateJobObjectW(null(), null());
            if handle.is_null() { return Err(io::Error::last_os_error()); }
            let job = Self(OwnedHandle::from_raw_handle(handle as RawHandle));
            let mut flags = 0u32;
            if SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) == 0
                || GetHandleInformation(handle, &mut flags) == 0
                || flags & HANDLE_FLAG_INHERIT != 0 {
                return Err(io::Error::last_os_error());
            }
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(job.0.as_raw_handle() as HANDLE, JobObjectExtendedLimitInformation, &limits as *const _ as _, size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32) == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(job)
        }
    }

    pub fn assign(&self, process: RawHandle) -> io::Result<()> {
        if unsafe { AssignProcessToJobObject(self.0.as_raw_handle() as HANDLE, process as HANDLE) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn contains(&self, process: RawHandle) -> bool {
        let mut member = 0;
        unsafe { IsProcessInJob(process as HANDLE, self.0.as_raw_handle() as HANDLE, &mut member) != 0 && member != 0 }
    }

    pub fn contains_pid(&self,pid:u32)->bool{
        if pid==0{return false;}
        let process=unsafe{OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,0,pid)};
        if process.is_null(){return false;}
        let process=unsafe{OwnedHandle::from_raw_handle(process as RawHandle)};
        self.contains(process.as_raw_handle())
    }
}

static PARENT_JOB: OnceLock<Result<Job, &'static str>> = OnceLock::new();

pub fn ensure_parent_job() -> Result<(), String> {
    let result = PARENT_JOB.get_or_init(|| {
        let job = Job::new().map_err(|_| "Could not create the desktop lifetime job.")?;
        let current = unsafe { GetCurrentProcess() as RawHandle };
        job.assign(current).map_err(|_| "Windows refused lifetime process containment. The engine was not launched.")?;
        if !job.contains(current) {
            std::mem::forget(job);
            return Err("Windows could not verify lifetime process containment. The engine was not launched.");
        }
        Ok(job)
    });
    result.as_ref().map(|_| ()).map_err(|e| (*e).to_owned())
}

struct LocalAllocation(*mut core::ffi::c_void);

impl Drop for LocalAllocation {
    fn drop(&mut self) {
        if !self.0.is_null() { unsafe { LocalFree(self.0); } }
    }
}

fn current_sid() -> io::Result<String> {
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 { return Err(io::Error::last_os_error()); }
        let token = OwnedHandle::from_raw_handle(token as RawHandle);
        let mut len = 0u32;
        GetTokenInformation(token.as_raw_handle() as HANDLE, TokenUser, null_mut(), 0, &mut len);
        if len < size_of::<TOKEN_USER>() as u32 || len > 65536 { return Err(io::Error::last_os_error()); }
        let mut bytes = vec![0usize; (len as usize + size_of::<usize>() - 1) / size_of::<usize>()];
        if GetTokenInformation(token.as_raw_handle() as HANDLE, TokenUser, bytes.as_mut_ptr() as _, len, &mut len) == 0 {
            return Err(io::Error::last_os_error());
        }
        let user = &*(bytes.as_ptr() as *const TOKEN_USER);
        let mut sid = null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut sid) == 0 { return Err(io::Error::last_os_error()); }
        let _owned = LocalAllocation(sid as _);
        let mut n = 0;
        while n < 512 && *sid.add(n) != 0 { n += 1; }
        if n == 512 { return Err(io::Error::other("Invalid security identifier.")); }
        String::from_utf16(std::slice::from_raw_parts(sid, n)).map_err(|_| io::Error::other("Invalid security identifier."))
    }
}

fn descriptor() -> io::Result<LocalAllocation> {
    let sid = current_sid()?;
    let sddl: Vec<u16> = format!("O:{sid}D:P(A;;FA;;;{sid})(A;;FA;;;SY)").encode_utf16().chain([0]).collect();
    unsafe {
        let mut sd: PSECURITY_DESCRIPTOR = null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), 1, &mut sd, null_mut()) == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(LocalAllocation(sd))
    }
}

fn acl_verified(file: &File, expected: &LocalAllocation) -> bool {
    unsafe {
        let mut actual_descriptor: PSECURITY_DESCRIPTOR = null_mut();
        let mut actual_owner: PSID = null_mut();
        let mut actual_acl: *mut ACL = null_mut();
        let status = GetSecurityInfo(file.as_raw_handle() as HANDLE, SE_FILE_OBJECT, DACL_SECURITY_INFORMATION | OWNER_SECURITY_INFORMATION, &mut actual_owner, null_mut(), &mut actual_acl, null_mut(), &mut actual_descriptor);
        let actual = LocalAllocation(actual_descriptor);
        if status != 0 || actual.0.is_null() || actual_acl.is_null() || actual_owner.is_null() { return false; }
        let mut expected_owner: PSID = null_mut();
        let mut expected_acl: *mut ACL = null_mut();
        let mut present = 0;
        let mut defaulted = 0;
        if GetSecurityDescriptorOwner(expected.0, &mut expected_owner, &mut defaulted) == 0 || expected_owner.is_null() || EqualSid(expected_owner, actual_owner) == 0 { return false; }
        if GetSecurityDescriptorDacl(expected.0, &mut present, &mut expected_acl, &mut defaulted) == 0 || present == 0 || expected_acl.is_null() { return false; }
        let mut control = 0;
        let mut revision = 0;
        if GetSecurityDescriptorControl(actual.0, &mut control, &mut revision) == 0 || control & SE_DACL_PROTECTED == 0 { return false; }
        if IsValidAcl(expected_acl) == 0 || IsValidAcl(actual_acl) == 0 { return false; }
        if (*actual_acl).AceCount != (*expected_acl).AceCount { return false; }
        for index in 0..(*expected_acl).AceCount as u32 {
            let mut left = null_mut();
            let mut right = null_mut();
            if GetAce(expected_acl, index, &mut left) == 0 || GetAce(actual_acl, index, &mut right) == 0 { return false; }
            let left = &*(left as *const ACCESS_ALLOWED_ACE);
            let right = &*(right as *const ACCESS_ALLOWED_ACE);
            if left.Header.AceType != 0 || right.Header.AceType != 0 || left.Header.AceFlags != right.Header.AceFlags || left.Mask != right.Mask
                || EqualSid(&left.SidStart as *const _ as PSID, &right.SidStart as *const _ as PSID) == 0 {
                return false;
            }
        }
        true
    }
}

pub fn create_private(path: &Path) -> io::Result<File> {
    let sd = descriptor()?;
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let attrs = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: 0 };
        let handle = CreateFileW(name.as_ptr(), GENERIC_WRITE | READ_CONTROL, 0, &attrs, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, null_mut());
        if handle == INVALID_HANDLE_VALUE { return Err(io::Error::last_os_error()); }
        let file = File::from_raw_handle(handle as RawHandle);
        if !acl_verified(&file, &sd) {
            drop(file);
            let _ = std::fs::remove_file(path);
            return Err(io::Error::other("Private file permissions could not be verified."));
        }
        Ok(file)
    }
}


fn directory_descriptor() -> io::Result<LocalAllocation> {
    let sid = current_sid()?;
    let sddl: Vec<u16> = format!("O:{sid}D:P(A;OICI;FA;;;{sid})(A;OICI;FA;;;SY)").encode_utf16().chain([0]).collect();
    unsafe {
        let mut sd: PSECURITY_DESCRIPTOR = null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), 1, &mut sd, null_mut()) == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(LocalAllocation(sd))
    }
}

fn local_drive_wide(path:&Path)->io::Result<Vec<u16>> {
    let text=path.to_str().ok_or_else(||io::Error::other("Invalid local Unicode security path."))?;
    let plain=text.strip_prefix(r"\\?\").unwrap_or(text).replace('/',"\\");
    let bytes=plain.as_bytes();
    if !path.is_absolute()||bytes.len()<3||!bytes[0].is_ascii_alphabetic()||bytes[1]!=b':'||bytes[2]!=b'\\'||plain.contains('\0')||plain.split('\\').skip(1).any(|p|p=="."||p==".."){
        return Err(io::Error::other("Only an absolute local drive security path is accepted."));
    }
    let extended=format!(r"\\?\{plain}");
    Ok(extended.encode_utf16().chain([0]).collect())
}

fn open_security(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::MetadataExt;
    let metadata = std::fs::symlink_metadata(path)?;
    if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::other("Reparse points are not trusted executable or workspace paths."));
    }
    let name=local_drive_wide(path)?;
    let handle = unsafe {
        CreateFileW(name.as_ptr(), READ_CONTROL, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            null(), OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, null_mut())
    };
    if handle == INVALID_HANDLE_VALUE { return Err(io::Error::last_os_error()); }
    let file = unsafe { File::from_raw_handle(handle as RawHandle) };
    if file.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::other("Reparse point encountered while opening path."));
    }
    Ok(file)
}

pub fn canonical_local_path(path: &Path) -> io::Result<std::path::PathBuf> {
    if !path.is_absolute() { return Err(io::Error::other("Path must be absolute.")); }
    let canonical = path.canonicalize()?;
    let text = canonical.to_str().ok_or_else(||io::Error::other("Invalid local Unicode path."))?;
    let plain = text.strip_prefix(r"\\?\").unwrap_or(text);
    let bytes = plain.as_bytes();
    if bytes.len() < 3 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' || bytes[2] != b'\\' {
        return Err(io::Error::other("Only a canonical local drive path is accepted."));
    }
    Ok(std::path::PathBuf::from(plain))
}

pub fn create_private_dir(path: &Path) -> io::Result<std::path::PathBuf> {
    if !path.is_absolute() { return Err(io::Error::other("Private directory must be absolute.")); }
    let parent = path.parent().ok_or_else(||io::Error::other("Private directory has no parent."))?;
    if !trusted_directory(parent) { return Err(io::Error::other("Private directory parent is not trusted.")); }
    let _parent = open_security(parent)?;
    let sd = directory_descriptor()?;
    let name=local_drive_wide(path)?;
    unsafe {
        let attrs = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: 0 };
        if CreateDirectoryW(name.as_ptr(), &attrs) == 0 { return Err(io::Error::last_os_error()); }
    }
    let result = (|| {
        let directory = open_security(path)?;
        if !directory.metadata()?.is_dir() || !acl_verified(&directory, &sd) {
            return Err(io::Error::other("Private directory permissions could not be verified."));
        }
        canonical_local_path(path)
    })();
    if result.is_err() { let _ = std::fs::remove_dir(path); }
    result
}

pub fn private_directory_verified(path:&Path)->bool{
    directory_descriptor().ok().is_some_and(|sd|open_security(path).is_ok_and(|f|f.metadata().is_ok_and(|m|m.is_dir())&&acl_verified(&f,&sd)))
}

fn trusted_sid_allocations() -> io::Result<Vec<LocalAllocation>> {
    let mut trusted = Vec::new();
    for sid in [current_sid()?, "S-1-5-18".into(), "S-1-5-32-544".into()] {
        let wide: Vec<u16> = sid.encode_utf16().chain([0]).collect();
        unsafe {
            let mut raw = null_mut();
            if ConvertStringSidToSidW(wide.as_ptr(), &mut raw) == 0 || raw.is_null() {
                return Err(io::Error::last_os_error());
            }
            trusted.push(LocalAllocation(raw as _));
        }
    }
    Ok(trusted)
}

fn trusted_acl(file: &File) -> bool {
    let Ok(sids) = trusted_sid_allocations() else { return false; };
    let allowed = |sid:PSID| !sid.is_null() && sids.iter().any(|known|unsafe{EqualSid(known.0 as PSID,sid)!=0});
    unsafe {
        let mut sd: PSECURITY_DESCRIPTOR = null_mut();
        let mut owner: PSID = null_mut();
        let mut acl: *mut ACL = null_mut();
        let status = GetSecurityInfo(file.as_raw_handle() as HANDLE, SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | OWNER_SECURITY_INFORMATION, &mut owner, null_mut(), &mut acl, null_mut(), &mut sd);
        let _owned = LocalAllocation(sd);
        if status != 0 || sd.is_null() || acl.is_null() || !allowed(owner) || IsValidAcl(acl)==0 { return false; }
        const WRITE_RIGHTS:u32 = 0x10000000 | 0x40000000 | 0x000d0000 | 0x00000156;
        for index in 0..(*acl).AceCount as u32 {
            let mut raw = null_mut();
            if GetAce(acl,index,&mut raw)==0 || raw.is_null(){return false;}
            let header = &*(raw as *const ACE_HEADER);
            if header.AceFlags & 0x08 != 0 { continue; }
            match header.AceType {
                0 => {
                    if (header.AceSize as usize) < size_of::<ACCESS_ALLOWED_ACE>() { return false; }
                    let ace = &*(raw as *const ACCESS_ALLOWED_ACE);
                    if ace.Mask & WRITE_RIGHTS != 0 && !allowed(&ace.SidStart as *const _ as PSID){return false;}
                },
                1 => {},
                _ => return false,
            }
        }
        true
    }
}

fn private_read_acl(file: &File) -> bool {
    let Ok(sids) = trusted_sid_allocations() else { return false; };
    let allowed = |sid:PSID| !sid.is_null() && sids.iter().any(|known|unsafe{EqualSid(known.0 as PSID,sid)!=0});
    unsafe {
        let mut sd: PSECURITY_DESCRIPTOR = null_mut();
        let mut owner: PSID = null_mut();
        let mut acl: *mut ACL = null_mut();
        let status = GetSecurityInfo(file.as_raw_handle() as HANDLE, SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | OWNER_SECURITY_INFORMATION, &mut owner, null_mut(), &mut acl, null_mut(), &mut sd);
        let _owned = LocalAllocation(sd);
        if status != 0 || sd.is_null() || acl.is_null() || !allowed(owner) || IsValidAcl(acl)==0 { return false; }
        for index in 0..(*acl).AceCount as u32 {
            let mut raw = null_mut();
            if GetAce(acl,index,&mut raw)==0 || raw.is_null(){return false;}
            let header = &*(raw as *const ACE_HEADER);
            if header.AceFlags & 0x08 != 0 { continue; }
            match header.AceType {
                0 => {
                    if (header.AceSize as usize) < size_of::<ACCESS_ALLOWED_ACE>() { return false; }
                    let ace = &*(raw as *const ACCESS_ALLOWED_ACE);
                    if ace.Mask != 0 && !allowed(&ace.SidStart as *const _ as PSID){return false;}
                },
                1 => {},
                _ => return false,
            }
        }
        true
    }
}



pub fn private_profile_verified(root:&Path)->bool{
 if !private_directory_verified(root){return false;}
 let mut pending=vec![root.to_owned()];let mut count=0usize;
 while let Some(p)=pending.pop(){count+=1;if count>10000{return false;}
  let Ok(f)=open_security(&p) else{return false;};let Ok(meta)=f.metadata() else{return false;};if !private_read_acl(&f){return false;}
  if meta.is_dir(){let Ok(entries)=std::fs::read_dir(&p) else{return false;};for entry in entries{let Ok(entry)=entry else{return false;};pending.push(entry.path());}}
  else if !meta.is_file(){return false;}
 }
 true
}
pub fn private_credential_source(path:&Path,home:&Path)->Option<std::path::PathBuf>{
    let real=canonical_local_path(path).ok()?;
    let home=canonical_local_path(home).ok()?;
    let input=path.to_str()?.strip_prefix(r"\\?\").unwrap_or(path.to_str()?);
    if Path::new(input)!=real||!trusted_chain(&real,&home)||real.file_name()?.to_str()? != "opencode.db"{return None;}
    let parent=real.parent()?;
    if !open_security(parent).is_ok_and(|f|f.metadata().is_ok_and(|m|m.is_dir())&&private_read_acl(&f)){return None;}
    let verify=|p:&Path|open_security(p).is_ok_and(|f|f.metadata().is_ok_and(|m|m.is_file())&&private_read_acl(&f));
    if !verify(&real){return None;}
    for suffix in ["-wal","-shm"]{let side=parent.join(format!("opencode.db{suffix}")); match std::fs::symlink_metadata(&side){Ok(_)=>if !verify(&side){return None;},Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},Err(_)=>return None,}}
    Some(real)
}
pub fn trusted_resource(path:&Path)->bool{
    path.is_absolute() && open_security(path).is_ok_and(|f| f.metadata().is_ok_and(|m|m.is_file()||m.is_dir())&&trusted_acl(&f))
}

pub fn trusted_directory(path:&Path)->bool{
    path.is_absolute() && open_security(path).is_ok_and(|f| f.metadata().is_ok_and(|m|m.is_dir())&&trusted_acl(&f))
}

fn trusted_chain(path:&Path, root:&Path)->bool{
    if !path.starts_with(root){return false;}
    let mut current=path.parent();
    while let Some(dir)=current{
        if !trusted_directory(dir){return false;}
        if dir==root{return true;}
        current=dir.parent();
    }
    false
}

pub fn trusted_opencode_exe(path:&Path,home:&Path)->Option<std::path::PathBuf>{
    if !path.file_name().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case("opencode.exe")){return None;}
    if !open_security(path).is_ok_and(|f|f.metadata().is_ok_and(|m|m.is_file())&&trusted_acl(&f)){return None;}
    let real=canonical_local_path(path).ok()?;
    let mut roots=vec![canonical_local_path(home).ok()?];
    for key in ["ProgramFiles","ProgramFiles(x86)","ProgramW6432"]{
        if let Some(root)=std::env::var_os(key).and_then(|p|canonical_local_path(Path::new(&p)).ok()){roots.push(root);}
    }
    if !roots.iter().any(|root|trusted_chain(&real,root)){return None;}
    Some(real)
}

pub fn find_opencode(home:&Path)->Option<std::path::PathBuf>{
    let mut dirs=vec![home.join(".opencode/bin"),home.join(".local/bin")];
    let mut npm_prefixes=vec![home.join("AppData/Roaming/npm")];
    if let Some(appdata)=std::env::var_os("APPDATA"){npm_prefixes.push(Path::new(&appdata).join("npm"));}
    npm_prefixes.extend(std::env::var_os("PATH").into_iter().flat_map(|p|std::env::split_paths(&p).take(128).collect::<Vec<_>>()));
    for prefix in npm_prefixes{
        dirs.push(prefix.join("node_modules/@opencode/cli-windows-x64/bin"));
        dirs.push(prefix.join("node_modules/@opencode/cli/node_modules/@opencode/cli-windows-x64/bin"));
    }
    let cwd=std::env::current_dir().ok().and_then(|p|canonical_local_path(&p).ok());
    dirs.extend(std::env::var_os("PATH").into_iter().flat_map(|p|std::env::split_paths(&p).take(128).collect::<Vec<_>>()));
    let mut seen=std::collections::HashSet::new();
    dirs.into_iter().filter_map(|dir|canonical_local_path(&dir).ok()).filter(|dir|Some(dir)!=cwd.as_ref()&&seen.insert(dir.clone())&&trusted_directory(dir))
        .find_map(|dir|trusted_opencode_exe(&dir.join("opencode.exe"),home))
}

pub fn read_opencode_version(binary:&Path,home:&Path)->Result<String,String>{
    use std::{io::Read,os::windows::process::CommandExt,process::{Command,Stdio},sync::mpsc,time::{Duration,Instant}};
    ensure_parent_job()?;
    let exe=trusted_opencode_exe(binary,home).ok_or("The installed OpenCode executable changed or is not trusted.")?;
    let job=Job::new().map_err(|_|"Could not create an owned OpenCode version job.")?;
    let mut command=Command::new(exe);
    command.arg("--version").current_dir(home).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x08000000);
    for key in ["LD_PRELOAD","LD_LIBRARY_PATH","NODE_OPTIONS","NODE_PATH","BUN_OPTIONS","PYTHONPATH","DYLD_INSERT_LIBRARIES"]{command.env_remove(key);}
    let mut child=command.spawn().map_err(|_|"Could not open installed OpenCode version.")?;
    if job.assign(child.as_raw_handle()).is_err()||!job.contains(child.as_raw_handle()){
        let _=child.kill();let _=child.wait();return Err("Windows refused the OpenCode version job.".into());
    }
    let result=(||->Result<String,String>{
        let output=child.stdout.take().ok_or("OpenCode version output unavailable.")?;
        let (tx,rx)=mpsc::sync_channel(1);
        std::thread::spawn(move||{let mut b=Vec::new();let result=output.take(4097).read_to_end(&mut b).map(|_|b);let _=tx.send(result);});
        let bytes=rx.recv_timeout(Duration::from_secs(8)).map_err(|_|"Installed OpenCode version check timed out.")?.map_err(|_|"Installed OpenCode version read failed.")?;
        if bytes.len()>4096{return Err("OpenCode version output exceeded its limit.".into());}
        let until=Instant::now()+Duration::from_secs(1);
        loop{if let Some(status)=child.try_wait().map_err(|_|"Could not monitor OpenCode version.")?{if !status.success(){return Err("Installed OpenCode version check failed.".into());}break;}if Instant::now()>=until{return Err("Installed OpenCode version process did not exit.".into());}std::thread::sleep(Duration::from_millis(20));}
        String::from_utf8(bytes).map_err(|_|"OpenCode version metadata invalid.".into())
    })();
    drop(job);
    if result.is_err(){let _=child.kill();let _=child.wait();}
    result
}

fn private_path_suffix()->io::Result<String>{
    use rand::RngCore;
    const ALPHABET:&[u8;32]=b"abcdefghijklmnopqrstuvwxyz234567";
    let mut bytes=[0u8;32];
    rand::rngs::OsRng.try_fill_bytes(&mut bytes).map_err(|_|io::Error::other("Could not generate private directory identity."))?;
    let mut suffix=String::with_capacity(52);
    let mut acc=0u32;
    let mut bits=0u32;
    for byte in bytes{
        acc=(acc<<8)|u32::from(byte);
        bits+=8;
        while bits>=5{bits-=5;suffix.push(ALPHABET[((acc>>bits)&31) as usize] as char);}
        acc&=(1u32<<bits)-1;
    }
    if bits!=0{suffix.push(ALPHABET[((acc<<(5-bits))&31) as usize] as char);}
    Ok(suffix)
}

pub const PRIVATE_WORKSPACE_TOO_LONG:&str="Windows temporary folder path is too long for a private OpenCode workspace.";

pub fn private_workspace_error(error:io::Error)->String{
    if error.kind()==io::ErrorKind::InvalidInput&&error.to_string()==PRIVATE_WORKSPACE_TOO_LONG{PRIVATE_WORKSPACE_TOO_LONG.into()}else{"Cannot create protected Windows OpenCode workspace.".into()}
}

fn bounded_private_workspace_path(parent:&Path,label:&str,suffix:&str)->io::Result<std::path::PathBuf>{
    let path=parent.join(format!("{label}{suffix}"));
    if path.to_string_lossy().encode_utf16().count()>180{return Err(io::Error::new(io::ErrorKind::InvalidInput,PRIVATE_WORKSPACE_TOO_LONG));}
    Ok(path)
}

pub fn private_workspace(prefix:&str)->io::Result<std::path::PathBuf>{
    let label=match prefix{"freefall-opencode-"=>"ffo-","freefall-opencode-service-"=>"ffs-","freefall-session-"=>"ffc-",_=>return Err(io::Error::other("Invalid private directory prefix."))};
    let parent=canonical_local_path(&std::env::temp_dir())?;
    if !trusted_directory(&parent){return Err(io::Error::other("Windows temporary parent is not trusted."));}
    let suffix=private_path_suffix()?;
    let path=bounded_private_workspace_path(&parent,label,&suffix)?;
    create_private_dir(&path)
}

pub struct PrivateSessionConfig {
    root: std::path::PathBuf,
    path: std::path::PathBuf,
}

impl PrivateSessionConfig {
    pub fn create(bytes: &[u8]) -> Result<Self, String> {
        use std::{io::Write, os::windows::fs::MetadataExt};
        let temp = std::env::temp_dir();
        if !temp.is_absolute() || !trusted_directory(&temp)
            || temp.ancestors().any(|entry| std::fs::symlink_metadata(entry).map_or(true, |m| !m.is_dir() || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)) {
            return Err("Could not create a private Windows session config.".into());
        }
        let root = private_workspace("freefall-session-")
            .map_err(|_| "Could not create a private Windows session config.")?;
        let path = root.join("session.toml");
        let guard = Self { root, path };
        let mut file = create_private(&guard.path)
            .map_err(|_| "Could not create a private Windows session config.")?;
        file.write_all(bytes).and_then(|_| file.sync_all())
            .map_err(|_| "Could not write private session config.")?;
        drop(file);
        Ok(guard)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for PrivateSessionConfig {
    fn drop(&mut self) {
        if private_directory_verified(&self.root) {
            if open_security(&self.path).is_ok_and(|f| f.metadata().is_ok_and(|m| m.is_file()) && descriptor().is_ok_and(|sd| acl_verified(&f, &sd))) {
                let _ = std::fs::remove_file(&self.path);
            }
            let _ = std::fs::remove_dir(&self.root);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, time::{Duration, Instant}};

    #[test]
    fn private_session_config_has_exact_acl_bytes_exclusive_identity_and_cleanup() {
        let bytes=b"log_sessions = false\napp_notes = false\nconfirmations = true\ndrive_allowed = false\nmax_tokens = 512\n";
        let first=PrivateSessionConfig::create(bytes).unwrap();
        let second=PrivateSessionConfig::create(bytes).unwrap();
        assert_ne!(first.path(),second.path());
        for guard in [&first,&second] {
            let path=guard.path();
            let root=path.parent().unwrap();
            assert!(private_directory_verified(root));
            assert!(root.file_name().unwrap().to_string_lossy().starts_with("ffc-"));
            assert_eq!(root.file_name().unwrap().to_string_lossy().len(),56);
            assert!(root.to_string_lossy().encode_utf16().count()<=180);
            assert_eq!(canonical_local_path(path).unwrap(),path);
            assert_eq!(std::fs::read(path).unwrap(),bytes);
            assert!(acl_verified(&open_security(path).unwrap(),&descriptor().unwrap()));
            assert!(create_private(path).is_err());
        }
        let first_path=first.path().to_owned();
        let first_root=first_path.parent().unwrap().to_owned();
        drop(first);
        assert!(!first_path.exists()&&!first_root.exists());
        let second_path=second.path().to_owned();
        let second_root=second_path.parent().unwrap().to_owned();
        let failing=(|| -> Result<(), ()> { let held=second; assert!(held.path().is_file()); Err(()) })();
        assert!(failing.is_err()&&!second_path.exists()&&!second_root.exists());
    }

    #[test]
    fn compact_private_workspace_names_keep_full_random_identity(){
        let mut seen=std::collections::BTreeSet::new();
        for _ in 0..64{let suffix=private_path_suffix().unwrap();assert_eq!(suffix.len(),52);assert!(suffix.bytes().all(|b|b.is_ascii_lowercase()||matches!(b,b'2'..=b'7')));assert!(seen.insert(suffix));}
        let suffix=private_path_suffix().unwrap();
        let too_long=std::path::PathBuf::from(format!(r"C:\{}", "x".repeat(150)));
        assert_eq!(private_workspace_error(bounded_private_workspace_path(&too_long,"ffs-",&suffix).unwrap_err()),PRIVATE_WORKSPACE_TOO_LONG);
        let root=private_workspace("freefall-opencode-service-").unwrap();
        assert_eq!(root.file_name().unwrap().to_string_lossy().len(),56);
        assert!(private_directory_verified(&root));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn protected_private_directories_and_local_paths() {
        let root = private_workspace("freefall-opencode-").unwrap();
        assert!(trusted_directory(&root));
        assert_eq!(canonical_local_path(&root).unwrap(), root);
        assert!(canonical_local_path(Path::new("relative")).is_err());
        let child = create_private_dir(&root.join("task")).unwrap();
        assert!(trusted_directory(&child));
        assert!(create_private_dir(&child).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn long_local_resource_paths_preserve_acl_and_reparse_checks() {
        let root=private_workspace("freefall-opencode-").unwrap();
        let mut deep=root.clone();
        while deep.to_string_lossy().encode_utf16().count()<280 {
            deep=deep.join("resource-component-012345678901234567890123456789");
            deep=create_private_dir(&deep).unwrap();
        }
        let valid=deep.join("verified.txt");
        std::fs::write(&valid,b"synthetic resource").unwrap();
        assert!(valid.to_string_lossy().encode_utf16().count()>260);
        assert!(trusted_directory(&deep)&&trusted_resource(&valid));
        let bad=deep.join("broad-write.txt");
        let sid=current_sid().unwrap();
        let sddl:Vec<u16>=format!("O:{sid}D:P(A;;FA;;;{sid})(A;;FA;;;WD)").encode_utf16().chain([0]).collect();
        unsafe {
            let mut sd:PSECURITY_DESCRIPTOR=null_mut();
            assert_ne!(ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(),1,&mut sd,null_mut()),0);
            let sd=LocalAllocation(sd);
            let attrs=SECURITY_ATTRIBUTES{nLength:size_of::<SECURITY_ATTRIBUTES>() as u32,lpSecurityDescriptor:sd.0,bInheritHandle:0};
            let name:Vec<u16>=format!(r"\\?\{}",bad.display()).encode_utf16().chain([0]).collect();
            let handle=CreateFileW(name.as_ptr(),GENERIC_WRITE|READ_CONTROL,0,&attrs,CREATE_NEW,FILE_ATTRIBUTE_NORMAL,null_mut());
            assert_ne!(handle,INVALID_HANDLE_VALUE);
            drop(File::from_raw_handle(handle as RawHandle));
        }
        assert!(!trusted_resource(&bad));
        let target=root.join("reparse-target");
        std::fs::create_dir(&target).unwrap();
        let reparse=root.join("reparse");
        std::os::windows::fs::symlink_dir(&target,&reparse).unwrap();
        assert!(!trusted_resource(&reparse));
        std::fs::remove_dir(&reparse).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn trusted_executable_rejects_non_exe_and_broad_write_acl() {
        let root = private_workspace("freefall-opencode-").unwrap();
        let executable = root.join("opencode.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &executable).unwrap();
        assert_eq!(trusted_opencode_exe(&executable,&root),Some(canonical_local_path(&executable).unwrap()));
        assert!(trusted_opencode_exe(&root.join("opencode.cmd"),&root).is_none());
        std::fs::remove_file(&executable).unwrap();
        let sid=current_sid().unwrap();
        let sddl:Vec<u16>=format!("O:{sid}D:P(A;;FA;;;{sid})(A;;FA;;;WD)").encode_utf16().chain([0]).collect();
        unsafe {
            let mut sd:PSECURITY_DESCRIPTOR=null_mut();
            assert_ne!(ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(),1,&mut sd,null_mut()),0);
            let sd=LocalAllocation(sd);
            let attrs=SECURITY_ATTRIBUTES{nLength:size_of::<SECURITY_ATTRIBUTES>() as u32,lpSecurityDescriptor:sd.0,bInheritHandle:0};
            let name:Vec<u16>=executable.as_os_str().encode_wide().chain([0]).collect();
            let handle=CreateFileW(name.as_ptr(),GENERIC_WRITE|READ_CONTROL,0,&attrs,CREATE_NEW,FILE_ATTRIBUTE_NORMAL,null_mut());
            assert_ne!(handle,INVALID_HANDLE_VALUE);
            drop(File::from_raw_handle(handle as RawHandle));
        }
        assert!(trusted_opencode_exe(&executable,&root).is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }


    #[test]
    fn protected_credential_source_requires_private_file_and_parent(){
        let root=private_workspace("freefall-opencode-").unwrap();
        let db=root.join("opencode.db");
        let mut f=create_private(&db).unwrap();f.write_all(b"synthetic fixture").unwrap();drop(f);
        assert_eq!(private_credential_source(&db,&root),Some(db.clone()));
        let other=root.join("wrong.db");std::fs::copy(&db,&other).unwrap();assert!(private_credential_source(&other,&root).is_none());
        let side=root.join("opencode.db-wal");let mut f=create_private(&side).unwrap();f.write_all(b"synthetic wal").unwrap();drop(f);
        assert_eq!(private_credential_source(&db,&root),Some(db.clone()));
        std::fs::remove_file(&side).unwrap();
        let sid=current_sid().unwrap();
        let sddl:Vec<u16>=format!("O:{sid}D:P(A;;FA;;;{sid})(A;;FR;;;WD)").encode_utf16().chain([0]).collect();
        unsafe{
            let mut sd:PSECURITY_DESCRIPTOR=null_mut();
            assert_ne!(ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(),1,&mut sd,null_mut()),0);
            let sd=LocalAllocation(sd);
            let attrs=SECURITY_ATTRIBUTES{nLength:size_of::<SECURITY_ATTRIBUTES>() as u32,lpSecurityDescriptor:sd.0,bInheritHandle:0};
            let name:Vec<u16>=side.as_os_str().encode_wide().chain([0]).collect();
            let handle=CreateFileW(name.as_ptr(),GENERIC_WRITE|READ_CONTROL,0,&attrs,CREATE_NEW,FILE_ATTRIBUTE_NORMAL,null_mut());
            assert_ne!(handle,INVALID_HANDLE_VALUE);
            drop(File::from_raw_handle(handle as RawHandle));
        }
        assert!(private_credential_source(&db,&root).is_none());
        assert!(!private_profile_verified(&root));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn native_npm_package_discovery_never_executes_shims(){
        let home=private_workspace("freefall-opencode-").unwrap();
        let npm=home.join("AppData/Roaming/npm/node_modules/@opencode/cli-windows-x64/bin");
        std::fs::create_dir_all(&npm).unwrap();
        std::fs::write(home.join("opencode.cmd"),b"synthetic shim").unwrap();
        let exe=npm.join("opencode.exe");
        std::fs::copy(std::env::current_exe().unwrap(),&exe).unwrap();
        assert_eq!(find_opencode(&home),Some(canonical_local_path(&exe).unwrap()));
        std::fs::remove_dir_all(&home).unwrap();
    }
    #[test]
    fn protected_create_new_file() {
        let path = std::env::temp_dir().join(format!("freefall-acl-test-{:032x}", rand::random::<u128>()));
        let mut file = create_private(&path).unwrap();
        file.write_all(b"fixture").unwrap();
        assert!(acl_verified(&file, &descriptor().unwrap()));
        drop(file);
        assert!(create_private(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"fixture");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn job_fixture() {
        if std::env::var("FREEFALL_JOB_FIXTURE").as_deref() != Ok("1") { return; }
        std::thread::sleep(Duration::from_secs(60));
    }

    #[test]
    fn parent_job_contains_children_before_assignment() {
        ensure_parent_job().unwrap();
        let parent = PARENT_JOB.get().unwrap().as_ref().unwrap();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "windows_platform::tests::job_fixture", "--nocapture"])
            .env("FREEFALL_JOB_FIXTURE", "1")
            .spawn().unwrap();
        let contained = parent.contains(child.as_raw_handle());
        let job = Job::new().unwrap();
        let nested = job.assign(child.as_raw_handle()).is_ok();
        drop(job);
        let deadline = Instant::now() + Duration::from_secs(5);
        let exited = loop {
            if child.try_wait().unwrap().is_some() { break true; }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        assert!(contained, "A new child did not inherit lifetime containment");
        assert!(nested && exited, "Per-session nested jobs could not stop the child");
    }

    #[test]
    fn owned_job_cleanup() {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "windows_platform::tests::job_fixture", "--nocapture"])
            .env("FREEFALL_JOB_FIXTURE", "1")
            .spawn().unwrap();
        let job = Job::new().unwrap();
        if job.assign(child.as_raw_handle()).is_err() {
            let _ = child.kill();
            let _ = child.wait();
            panic!("Windows refused the fixture job");
        }
        drop(job);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if child.try_wait().unwrap().is_some() { break; }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("Owned job did not stop its fixture");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}
