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

pub fn ordinary_input_desktop_reason() -> Result<(), &'static str> {
    unsafe {
        let station = GetProcessWindowStation().map_err(|_| "desktop_station_unavailable")?;
        if !object_name(HANDLE(station.0)).is_some_and(|s| s.eq_ignore_ascii_case("WinSta0")) {
            return Err("desktop_station_unavailable");
        }
        let thread = GetThreadDesktop(GetCurrentThreadId()).map_err(|_| "desktop_locked_or_secure")?;
        let input = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS).map_err(|_| "desktop_locked_or_secure")?;
        let ordinary = object_name(HANDLE(thread.0)).is_some_and(|s| s.eq_ignore_ascii_case("Default"))
            && object_name(HANDLE(input.0)).is_some_and(|s| s.eq_ignore_ascii_case("Default"))
            && receives_input(HANDLE(thread.0)) && receives_input(HANDLE(input.0));
        let _ = CloseDesktop(input);
        ordinary.then_some(()).ok_or("desktop_locked_or_secure")
    }
}

pub fn ordinary_input_desktop() -> bool { ordinary_input_desktop_reason().is_ok() }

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

fn token_identity_result(pid: u32) -> Result<Identity, &'static str> {
    let process = Handle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(|_| "token_unverified")? });
    let mut raw = HANDLE::default();
    unsafe { OpenProcessToken(process.0, TOKEN_QUERY, &mut raw).map_err(|_| "token_unverified")?; }
    let token = Handle(raw);
    let elevated: u32 = fixed_token_info(token.0, TokenElevation).ok_or("token_unverified")?;
    let ui_access: u32 = fixed_token_info(token.0, TokenUIAccess).ok_or("token_unverified")?;
    let session: u32 = fixed_token_info(token.0, TokenSessionId).ok_or("token_unverified")?;
    let stats: TOKEN_STATISTICS = fixed_token_info(token.0, TokenStatistics).ok_or("token_unverified")?;
    if elevated != 0 { return Err("elevated_token"); }
    if ui_access != 0 { return Err("uiaccess_token"); }
    if session == 0 { return Err("session_unavailable"); }
    let mut length = 0u32;
    let mut buffer = [0usize; 128];
    unsafe {
        GetTokenInformation(token.0, TokenIntegrityLevel, Some(buffer.as_mut_ptr().cast::<c_void>()),
            size_of_val(&buffer) as u32, &mut length).map_err(|_| "token_unverified")?;
        if length < size_of::<TOKEN_MANDATORY_LABEL>() as u32 || length as usize > size_of_val(&buffer) {
            return Err("token_unverified");
        }
        let label = &*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>();
        let sid = label.Label.Sid;
        let base = buffer.as_ptr() as usize;
        let addr = sid.0 as usize;
        if addr < base || addr.checked_add(12).ok_or("token_unverified")? > base.checked_add(length as usize).ok_or("token_unverified")?  {
            return Err("token_unverified");
        }
        let count = GetSidSubAuthorityCount(sid);
        if count.is_null() || *count == 0 || *count > 15 {
            return Err("token_unverified");
        }
        if addr.checked_add(8+4*(*count as usize)).ok_or("token_unverified")? > base.checked_add(length as usize).ok_or("token_unverified")? || !IsValidSid(sid).as_bool() {
            return Err("token_unverified");
        }
        let sub = GetSidSubAuthority(sid, (*count as u32)-1);
        if sub.is_null() {
            return Err("token_unverified");
        }
        let rid = *sub;
        if !(0x1000..0x3000).contains(&rid) {
            return Err("integrity_unsupported");
        }
    }
    Ok(Identity { session, auth_low: stats.AuthenticationId.LowPart, auth_high: stats.AuthenticationId.HighPart })
}

fn token_identity(pid: u32) -> Option<Identity> { token_identity_result(pid).ok() }

pub fn ordinary_client_reason()->Result<(), &'static str>{
    token_identity_result(unsafe{GetCurrentProcessId()})?;
    ordinary_input_desktop_reason()
}

pub fn ordinary_client()->bool{ordinary_client_reason().is_ok()}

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

pub fn plain_edit_focus(target: DesktopTarget) -> Result<freefall_client_core::desktop_scope::FocusIdentity,String> {
    use windows::Win32::Foundation::{LPARAM,WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
    use windows::Win32::UI::WindowsAndMessaging::{
        GUITHREADINFO,GWL_STYLE,GetGUIThreadInfo,GetWindowLongPtrW,GetWindowThreadProcessId,
        IsWindowVisible,SMTO_ABORTIFHUNG,SMTO_BLOCK,SendMessageTimeoutW,
    };
    if !ordinary_input_desktop() || probe::start_time(target.binding.pid)!=Some(target.binding.start_time) {
        return Err("desktop_focus_unverified".into());
    }
    let root=probe::hwnd(target.window_id as isize);
    if root.0.is_null() || probe::pid_of(root)!=target.binding.pid {
        return Err("desktop_focus_unverified".into());
    }
    let child=unsafe {
        let thread=GetWindowThreadProcessId(root,None);
        if thread==0 {return Err("desktop_focus_unverified".into())}
        let mut info=GUITHREADINFO{cbSize:size_of::<GUITHREADINFO>() as u32,..Default::default()};
        GetGUIThreadInfo(thread,&mut info).map_err(|_|"desktop_focus_unverified")?;
        if !info.hwndFocus.0.is_null() && !info.hwndCaret.0.is_null() && info.hwndFocus!=info.hwndCaret {
            return Err("desktop_focus_unverified".into());
        }
        let h=if info.hwndFocus.0.is_null(){info.hwndCaret}else{info.hwndFocus};
        if h.0.is_null() || h==root || GetAncestor(h,GA_ROOT)!=root || probe::pid_of(h)!=target.binding.pid
            || GetWindowThreadProcessId(h,None)!=thread
            || !IsWindowVisible(h).as_bool() || !IsWindowEnabled(h).as_bool()
            || !probe::class_name(h).eq_ignore_ascii_case("Edit") {
            return Err("desktop_focus_unverified".into());
        }
        let style=GetWindowLongPtrW(h,GWL_STYLE);
        if style==0 || style & (0x20|0x800)!=0 {return Err("desktop_focus_unverified".into())}
        let mut password_char=usize::MAX;
        let result=SendMessageTimeoutW(h,0x00D2,WPARAM(0),LPARAM(0),SMTO_ABORTIFHUNG|SMTO_BLOCK,80,Some(&mut password_char));
        if result.0==0 || password_char!=0 {return Err("desktop_focus_unverified".into())}
        h
    };
    let plain_uia=unsafe {
        use windows::Win32::System::Com::{CoCreateInstance,CLSCTX_INPROC_SERVER};
        use windows::Win32::UI::Accessibility::{CUIAutomation,IUIAutomation,UIA_EditControlTypeId};
        let automation:IUIAutomation=CoCreateInstance(&CUIAutomation,None,CLSCTX_INPROC_SERVER).map_err(|_|"desktop_focus_unverified")?;
        let element=automation.ElementFromHandle(child).map_err(|_|"desktop_focus_unverified")?;
        element.CurrentControlType().map_err(|_|"desktop_focus_unverified")?==UIA_EditControlTypeId
            && !element.CurrentIsPassword().map_err(|_|"desktop_focus_unverified")?.as_bool()
            && element.CurrentIsEnabled().map_err(|_|"desktop_focus_unverified")?.as_bool()
            && element.CurrentProcessId().map_err(|_|"desktop_focus_unverified")? as u32==target.binding.pid
            && element.CurrentNativeWindowHandle().map_err(|_|"desktop_focus_unverified")?.0 as usize==child.0 as usize
    };
    if !plain_uia || !ordinary_input_desktop() || probe::pid_of(child)!=target.binding.pid
        || probe::start_time(target.binding.pid)!=Some(target.binding.start_time) {
        return Err("desktop_focus_unverified".into());
    }
    Ok(freefall_client_core::desktop_scope::FocusIdentity{
        window_id:target.window_id,owner:target.binding,endpoint_id:child.0 as usize as u64,plain_editable:true,
    })
}

