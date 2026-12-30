//! What Windows is asked for beyond the window library.

use hp2::pic::Pic;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW};

pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
pub fn registry_number(key: &str, name: &str) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    // SAFETY: the value goes into four bytes and it is told so
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(),
                     (&raw mut v).cast(), &mut n)
    };
    (r == 0).then_some(v)
}
pub fn registry_text(key: &str, name: &str) -> Option<String> {
    let mut buf = vec![0u16; 1024];
    let mut n = (buf.len() * 2) as u32;
    // SAFETY: n is the room of buf in bytes
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(),
                     buf.as_mut_ptr().cast(), &mut n)
    };
    (r == 0).then(|| String::from_utf16_lossy(&buf[..(n as usize / 2).saturating_sub(1)]))
}
/// Where the port's setup put the game.
pub fn installed_game() -> String {
    registry_text("Software\\NFSHP2Port", "InstallDir").unwrap_or_default()
}
/// A file in the program Windows has for it; `verb`: "open", "edit". False: there is none.
pub fn open(path: &Path, verb: &str) -> bool {
    start(verb, path.as_ref(), None)
}
/// The folder of a file in the Explorer, the file chosen there.
pub fn reveal(path: &Path) -> bool {
    // (the checks would open it on the player's own desktop)
    cfg!(feature = "check") || start("open", "explorer.exe".as_ref(), Some(&format!("/select,\"{}\"", path.display())))
}
fn start(verb: &str, what: &OsStr, with: Option<&str>) -> bool {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let with = with.map(wide);
    let with = with.as_ref().map_or(std::ptr::null(), |w| w.as_ptr());
    // SAFETY: the strings end in zeros and live through the call
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), wide(verb).as_ptr(), wide(what).as_ptr(), with, std::ptr::null(), 1) };
    r as isize > 32
}
/// The main screen's size at Windows' own scale.
pub fn screen() -> [f32; 2] {
    use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    // SAFETY: numbers in, numbers out
    let (w, h, dpi) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN), GetDpiForSystem()) };
    [w, h].map(|n| n as f32 * 96.0 / dpi.max(96) as f32)
}
/// Windows' sound of something not done.
pub fn beep() {
    if cfg!(feature = "check") {
        return;
    }
    // SAFETY: a number in, nothing out
    unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(0x30);
    }
}
/// The window's title bar dark or light, as the rest of it.
pub fn dark_title(hwnd: isize, dark: bool) {
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    let on = dark as i32;
    // SAFETY: the attribute is a BOOL; a Windows without it answers an error
    unsafe {
        DwmSetWindowAttribute(hwnd as _, 20, (&raw const on).cast(), 4);
    }
}
/// What a command prints goes to the console it was started from (this is a program with a window: it has none of its own).
pub fn attach_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // SAFETY: no console to attach to is only an error answered
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}
/// The languages Windows speaks to its user, the first the most wanted: "de-DE".
pub fn languages() -> Vec<String> {
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut n, mut size) = (0, 0);
    // SAFETY: the first call says how much the second writes, names each with a zero and one more at the end
    unsafe {
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, std::ptr::null_mut(), &mut size) == 0 {
            return Vec::new();
        }
        let mut names = vec![0u16; size as usize];
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, names.as_mut_ptr(), &mut size) == 0 {
            return Vec::new();
        }
        String::from_utf16_lossy(&names).split('\0').filter(|s| !s.is_empty()).map(String::from).collect()
    }
}
pub fn message(title: &str, text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
    #[cfg(feature = "check")]
    eprintln!("{title}: {text}");
    if cfg!(not(feature = "check")) {
        // SAFETY: the strings end in zeros and live through the call
        unsafe {
            MessageBoxW(std::ptr::null_mut(), wide(text).as_ptr(), wide(title).as_ptr(), MB_ICONERROR);
        }
    }
}
/// An error of the program itself on the window's thread ends it: it says so, and keeps what is known of it in a file.
/// (A job's thread gives its error back to the window.)
pub fn tell_of_panics(title: &'static str) {
    let main = std::thread::current().id();
    std::panic::set_hook(Box::new(move |e| {
        let log = std::env::home_dir().unwrap_or_default().join(".modtool.log");
        let text = format!("{title} {}\n{e}\n{}\n", crate::VERSION, std::backtrace::Backtrace::force_capture());
        #[cfg(feature = "check")]
        eprintln!("{text}");
        if std::thread::current().id() == main {
            let _ = std::fs::write(&log, text);
            message(title, &format!("{}\n\n{e}\n\n{}", crate::lang::tr("An error in the program: it has to close. The game's files are as they were last saved."), log.display()));
        }
    }));
}
/// The desktop this thread's windows go to: "Default" is the one on the screen.
#[cfg(feature = "check")]
pub fn desktop() -> String {
    use windows_sys::Win32::System::StationsAndDesktops::{GetThreadDesktop, GetUserObjectInformationW, UOI_NAME};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    let (mut buf, mut n) = ([0u16; 256], 0u32);
    // SAFETY: the room of buf is told in bytes
    let ok = unsafe { GetUserObjectInformationW(GetThreadDesktop(GetCurrentThreadId()) as _, UOI_NAME, buf.as_mut_ptr().cast(), 512, &mut n) };
    if ok == 0 { String::new() } else { String::from_utf16_lossy(&buf[..(n as usize / 2).saturating_sub(1)]) }
}
/// The largest picture of an .ico; its large ones are PNGs.
pub fn largest_icon(ico: &[u8]) -> Option<Pic> {
    let u32_at = |i: usize| Some(u32::from_le_bytes(ico.get(i..i + 4)?.try_into().ok()?) as usize);
    let n = *ico.get(4)? as usize;
    (0..n).filter_map(|i| {
        let e = 6 + i * 16;
        let at = u32_at(e + 12)?;
        Pic::decode(ico.get(at..at + u32_at(e + 8)?)?).ok().map(|p| p.0)
    }).max_by_key(|p| p.w)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_icon_has_a_large_picture() {
        let p = super::largest_icon(include_bytes!("../modtool.ico")).unwrap();
        assert!(p.w >= 48 && p.w == p.h, "{} x {}", p.w, p.h);
    }
}
