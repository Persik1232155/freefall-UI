use std::ffi::c_void;
use std::mem::{size_of, size_of_val};

use freefall_client_core::desktop_scope::{DesktopRect, DesktopSnapshot, DesktopTarget, DesktopWindow};
use freefall_client_core::privacy::{TargetBinding, is_password_manager};
use windows::Win32::Foundation::{CloseHandle, HANDLE, POINT};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, IsValidSid,
    TOKEN_INFORMATION_CLASS, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TOKEN_STATISTICS,
    TokenElevation, TokenIntegrityLevel, TokenSessionId, TokenStatistics, TokenUIAccess,
};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, GetProcessWindowStation,
    GetThreadDesktop, GetUserObjectInformationW, OpenInputDesktop, UOI_IO, UOI_NAME,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThreadId, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, WindowFromPoint};

use super::probe;
use crate::winlist::{self, RawWindow};

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { let _ = CloseHandle(self.0); }
    }
}

fn object_name(h: HANDLE) -> Option<String> {
    let mut buffer = [0u16; 256];
    let mut needed = 0u32;
    unsafe {
        GetUserObjectInformationW(
            h, UOI_NAME, Some(buffer.as_mut_ptr().cast::<c_void>()),
            size_of_val(&buffer) as u32, Some(&mut needed),
        ).ok()?;
    }
    if needed == 0 || needed as usize > size_of_val(&buffer) {
        return None;
    }
    let end = buffer.iter().position(|v| *v == 0)?;
    Some(String::from_utf16_lossy(&buffer[..end]))
}

fn receives_input(h: HANDLE) -> bool {
    let mut value = 0i32;
    let mut needed = 0u32;
    unsafe {
        GetUserObjectInformationW(h, UOI_IO,
            Some((&mut value as *mut i32).cast::<c_void>()), size_of::<i32>() as u32,
            Some(&mut needed)).is_ok() && value != 0
    }
}

pub fn ordinary_input_desktop() -> bool {
    unsafe {
        let Ok(station) = GetProcessWindowStation() else { return false };
        if !object_name(HANDLE(station.0)).is_some_and(|s| s.eq_ignore_ascii_case("WinSta0")) {
            return false;
        }
        let Ok(thread) = GetThreadDesktop(GetCurrentThreadId()) else { return false };
        let Ok(input) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) else { return false };
        let ordinary = object_name(HANDLE(thread.0)).is_some_and(|s| s.eq_ignore_ascii_case("Default"))
            && object_name(HANDLE(input.0)).is_some_and(|s| s.eq_ignore_ascii_case("Default"))
            && receives_input(HANDLE(thread.0)) && receives_input(HANDLE(input.0));
        let _ = CloseDesktop(input);
        ordinary
    }
}

fn fixed_token_info<T: Default>(token: HANDLE, info: TOKEN_INFORMATION_CLASS) -> Option<T> {
    let mut value = T::default();
    let mut length = 0u32;
    unsafe {
        GetTokenInformation(token, info, Some((&mut value as *mut T).cast::<c_void>()),
            size_of::<T>().try_into().ok()?, &mut length).ok()?;
    }
    (length as usize == size_of::<T>()).then_some(value)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Identity {
    session: u32,
    auth_low: u32,
    auth_high: i32,
}

fn token_identity(pid: u32) -> Option<Identity> {
    let process = Handle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()? });
    let mut raw = HANDLE::default();
    unsafe { OpenProcessToken(process.0, TOKEN_QUERY, &mut raw).ok()?; }
    let token = Handle(raw);
    let elevated: u32 = fixed_token_info(token.0, TokenElevation)?;
    let ui_access: u32 = fixed_token_info(token.0, TokenUIAccess)?;
    let session: u32 = fixed_token_info(token.0, TokenSessionId)?;
    let stats: TOKEN_STATISTICS = fixed_token_info(token.0, TokenStatistics)?;
    if elevated != 0 || ui_access != 0 || session == 0 {
        return None;
    }
    let mut length = 0u32;
    let mut buffer = [0usize; 128];
    unsafe {
        GetTokenInformation(token.0, TokenIntegrityLevel, Some(buffer.as_mut_ptr().cast::<c_void>()),
            size_of_val(&buffer) as u32, &mut length).ok()?;
        if length < size_of::<TOKEN_MANDATORY_LABEL>() as u32 || length as usize > size_of_val(&buffer) {
            return None;
        }
        let label = &*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>();
        let sid = label.Label.Sid;
        let base = buffer.as_ptr() as usize;
        let addr = sid.0 as usize;
        if addr < base || addr.checked_add(12)? > base.checked_add(length as usize)?  {
            return None;
        }
        let count = GetSidSubAuthorityCount(sid);
        if count.is_null() || *count == 0 || *count > 15 {
            return None;
        }
        if addr.checked_add(8+4*(*count as usize))? > base.checked_add(length as usize)? || !IsValidSid(sid).as_bool() {
            return None;
        }
        let sub = GetSidSubAuthority(sid, (*count as u32)-1);
        if sub.is_null() {
            return None;
        }
        let rid = *sub;
        if !(0x1000..0x3000).contains(&rid) {
            return None;
        }
    }
    Some(Identity { session, auth_low: stats.AuthenticationId.LowPart, auth_high: stats.AuthenticationId.HighPart })
}

fn rect_of(raw: &RawWindow) -> Option<DesktopRect> {
    let [l,t,r,b] = raw.bounds;
    let w = u32::try_from(i64::from(r)-i64::from(l)).ok()?;
    let h = u32::try_from(i64::from(b)-i64::from(t)).ok()?;
    (w > 0 && h > 0).then_some(DesktopRect { x:i64::from(l), y:i64::from(t), w, h })
}

fn intersects(a: DesktopRect, b: DesktopRect) -> bool {
    a.x < b.x.saturating_add(i64::from(b.w)) && b.x < a.x.saturating_add(i64::from(a.w))
        && a.y < b.y.saturating_add(i64::from(b.h)) && b.y < a.y.saturating_add(i64::from(a.h))
}

fn ordinary_app(raw: &RawWindow, image: &str) -> bool {
    if !raw.on_screen() || raw.see_through || raw.excluded_from_capture || raw.tool
        || raw.frame_host || raw.class.is_empty() || winlist::is_shell_window(&raw.class)
        || is_password_manager(image, &probe::title(raw.hwnd))
    {
        return false;
    }
    let name = image.rsplit(['\\','/']).next().unwrap_or("").to_ascii_lowercase();
    if name == "explorer.exe" {
        return winlist::FOLDER_CLASSES.contains(&raw.class.as_str());
    }
    if matches!(name.as_str(),
        "" | "consent.exe" | "logonui.exe" | "credentialuibroker.exe" | "winlogon.exe"
        | "taskmgr.exe" | "securityhealthsystray.exe" | "securityhealthhost.exe"
        | "sechealthui.exe" | "lsass.exe" | "csrss.exe" | "wininit.exe" | "services.exe"
        | "dwm.exe" | "shellexperiencehost.exe" | "startmenuexperiencehost.exe"
        | "applicationframehost.exe" | "systemsettings.exe" | "lockapp.exe"
        | "freefall-desktop.exe" | "freefall-windows.exe" | "freefall.exe"
    ) {
        return false;
    }
    true
}

pub fn snapshot(display: u32, region: DesktopRect) -> DesktopSnapshot {
    let mut complete = display != 0 && region.w > 0 && region.h > 0 && ordinary_input_desktop();
    let Some(own) = token_identity(unsafe { GetCurrentProcessId() }) else {
        return DesktopSnapshot {display, region, complete:false, windows:Vec::new()};
    };
    let raws = probe::raw_windows();
    if raws.is_empty() {
        complete = false;
    }
    let mut windows = Vec::new();
    for raw in raws {
        if !raw.visible || raw.cloaked || raw.iconic {
            continue;
        }
        let Some(rect) = rect_of(&raw) else {
            complete = false;
            continue;
        };
        if !intersects(rect, region) {
            continue;
        }
        let pid = raw.pid;
        let owner = probe::start_time(pid).map(|start_time| TargetBinding { pid, start_time });
        let eligible = owner.is_some() && raw.hwnd != 0
            && token_identity(pid) == Some(own)
            && probe::image_path(pid).is_some_and(|image| ordinary_app(&raw, &image));
        windows.push(DesktopWindow { id:raw.hwnd as u64, owner, rect, eligible });
    }
    DesktopSnapshot {display, region, complete:complete && ordinary_input_desktop(), windows}
}

pub fn validate_native_pointer(target: DesktopTarget, points: &[(f64,f64)]) -> bool {
    if !ordinary_input_desktop() || points.is_empty() || probe::start_time(target.binding.pid) != Some(target.binding.start_time) {
        return false;
    }
    for &(x,y) in points {
        if !x.is_finite() || !y.is_finite() || x < i32::MIN as f64 || y < i32::MIN as f64
            || x >= i32::MAX as f64 || y >= i32::MAX as f64 {
            return false;
        }
        let h = unsafe { WindowFromPoint(POINT {x:x.floor() as i32,y:y.floor() as i32}) };
        let root = unsafe { GetAncestor(h, GA_ROOT) };
        if h.0.is_null() || root.0.is_null() || root.0 as usize as u64 != target.window_id
            || probe::pid_of(h) != target.binding.pid
            || probe::pid_of(root) != target.binding.pid
            || probe::start_time(target.binding.pid) != Some(target.binding.start_time)
        {
            return false;
        }
    }
    ordinary_input_desktop()
}

pub fn redact_unapproved(snapshot: &DesktopSnapshot) -> Result<Vec<[f64;4]>, &'static str> {
    if !snapshot.complete {
        return Err("desktop_capture_unverified");
    }
    let region = snapshot.region;
    let mut redactions = Vec::new();
    for w in &snapshot.windows {
        if w.eligible { continue; }
        let x = w.rect.x.max(region.x);
        let y = w.rect.y.max(region.y);
        let right = w.rect.x.saturating_add(i64::from(w.rect.w))
            .min(region.x.saturating_add(i64::from(region.w)));
        let bottom = w.rect.y.saturating_add(i64::from(w.rect.h))
            .min(region.y.saturating_add(i64::from(region.h)));
        if right > x && bottom > y {
            redactions.push([x as f64,y as f64,(right-x) as f64,(bottom-y) as f64]);
        }
    }
    Ok(redactions)
}

pub fn snapshot_diagnostic(display:u32, region:DesktopRect)->&'static str {
    if display==0 || region.w==0 || region.h==0 {return "display_region_invalid"}
    if !ordinary_input_desktop(){return "nonordinary_input_desktop"}
    let Ok(h)= (unsafe {OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,false,GetCurrentProcessId())}) else {return "client_process_query_failed"};
    let process=Handle(h);
    let mut raw=HANDLE::default();
    if unsafe{OpenProcessToken(process.0,TOKEN_QUERY,&mut raw)}.is_err(){return "client_token_query_failed"}
    let token=Handle(raw);
    match fixed_token_info::<u32>(token.0,TokenElevation){Some(0)=>{},Some(_)=>return "client_token_elevated",None=>return "client_elevation_unverified"}
    match fixed_token_info::<u32>(token.0,TokenUIAccess){Some(0)=>{},Some(_)=>return "client_token_uiaccess",None=>return "client_uiaccess_unverified"}
    match fixed_token_info::<u32>(token.0,TokenSessionId){Some(0)=>return "client_session_zero",Some(_)=>{},None=>return "client_session_unverified"}
    if token_identity(unsafe{GetCurrentProcessId()}).is_none(){return "client_integrity_or_logon_unverified"}
    let raws=probe::raw_windows();
    if raws.is_empty(){return "window_enumeration_empty"}
    if raws.iter().any(|w|w.visible&&!w.cloaked&&!w.iconic&&rect_of(w).is_none()){return "visible_window_geometry_unverified"}
    if !ordinary_input_desktop(){return "input_desktop_changed"}
    "snapshot_other_or_transient"
}
