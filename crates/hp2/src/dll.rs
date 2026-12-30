//! Two libraries of others carried inside the program: libsndfile (music files) and OpenCV's FFmpeg (videos). They are
//! unpacked to the temporary folder when first asked for, and looked over before they are loaded.

use crate::{Res, bail, fault};
use sha1::{Digest, Sha1};
use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::OnceLock;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};

pub struct Dll {
    name: &'static str,
    /// Deflated.
    packed: &'static [u8],
    size: usize,
    sha1: &'static str,
    at: OnceLock<Res<usize>>,
}
pub static SNDFILE: Dll = Dll {
    name: "libsndfile_x64.dll",
    packed: include_bytes!("../lib/libsndfile_x64.dll.z"),
    size: 2364416,
    sha1: "e74ec895f4dcb2ac5e4531feb14ceff9f52fa62b",
    at: OnceLock::new(),
};
pub static FFMPEG: Dll = Dll {
    name: "opencv_videoio_ffmpeg500_64.dll",
    packed: include_bytes!("../lib/opencv_videoio_ffmpeg500_64.dll.z"),
    size: 30876160,
    sha1: "276983bb99ad070b930d8a83f8493b7307de6052",
    at: OnceLock::new(),
};

impl Dll {
    fn is_it(&self, b: &[u8]) -> bool {
        b.len() == self.size && Sha1::digest(b).iter().map(|b| format!("{b:02x}")).collect::<String>() == self.sha1
    }
    fn unpack(&self) -> Res<PathBuf> {
        let dir = std::env::temp_dir().join("modtool").join(&self.sha1[..12]);
        let to = dir.join(self.name);
        if std::fs::read(&to).is_ok_and(|b| self.is_it(&b)) {
            return Ok(to);
        }
        let mut b = Vec::with_capacity(self.size);
        flate2::read::DeflateDecoder::new(self.packed).read_to_end(&mut b)?;
        if !self.is_it(&b) {
            bail!("%s is damaged in the program", self.name);
        }
        std::fs::create_dir_all(&dir)?;
        let new = dir.join(format!("{}.{}", self.name, std::process::id()));
        std::fs::write(&new, &b)?;
        if let Err(e) = std::fs::rename(&new, &to) {
            // another of us may have been quicker, and has it loaded
            let _ = std::fs::remove_file(&new);
            if !std::fs::read(&to).is_ok_and(|b| self.is_it(&b)) {
                return Err(e.into());
            }
        }
        Ok(to)
    }
    fn load(&self) -> Res<usize> {
        let to = self.unpack()?;
        let wide: Vec<u16> = to.as_os_str().encode_wide().chain([0]).collect();
        let how = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
        let h = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), how) };
        if h.is_null() {
            return Err(fault!("%s does not load: %s", self.name, std::io::Error::last_os_error().to_string()));
        }
        Ok(h as usize)
    }
    /// A function of it.
    ///
    /// # Safety
    /// F is that function's type.
    pub unsafe fn get<F: Copy>(&self, name: &std::ffi::CStr) -> Res<F> {
        assert_eq!(size_of::<F>(), size_of::<usize>());
        let h = self.at.get_or_init(|| self.load()).clone()?;
        let f = unsafe { GetProcAddress(h as _, name.as_ptr().cast()) };
        let f = f.ok_or_else(|| fault!("%s has no %s", self.name, name.to_string_lossy().into_owned()))?;
        Ok(unsafe { std::mem::transmute_copy(&f) })
    }
}
