use std::{fs::File, io, mem::{size_of, zeroed}, os::windows::{ffi::OsStrExt, io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle}}, path::Path, ptr::{null, null_mut}, sync::OnceLock};
use windows_sys::Win32::{
    Foundation::{GetHandleInformation, LocalFree, SetHandleInformation, GENERIC_WRITE, INVALID_HANDLE_VALUE, HANDLE, HANDLE_FLAG_INHERIT},
    Security::{Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SE_FILE_OBJECT}, EqualSid, GetAce, GetSecurityDescriptorControl, GetSecurityDescriptorDacl, GetSecurityDescriptorOwner, GetTokenInformation, IsValidAcl, ACCESS_ALLOWED_ACE, ACL, DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SE_DACL_PROTECTED, TOKEN_QUERY, TOKEN_USER, TokenUser},
    Storage::FileSystem::{CreateFileW, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, READ_CONTROL},
    System::{JobObjects::{AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, SetInformationJobObject, JobObjectExtendedLimitInformation, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE}, Threading::{GetCurrentProcess, OpenProcessToken}},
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

    fn contains(&self, process: RawHandle) -> bool {
        let mut member = 0;
        unsafe { IsProcessInJob(process as HANDLE, self.0.as_raw_handle() as HANDLE, &mut member) != 0 && member != 0 }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, time::{Duration, Instant}};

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
