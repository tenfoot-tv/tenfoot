//! Windows: the icon inside a program's .exe, or a shortcut's target
//! (handoff §2 A, "extract from a program's .exe").
//!
//! The largest picture is asked for at 256 pixels with `PrivateExtractIconsW`;
//! the icon's colour and mask bitmaps are read with `GetDIBits`. A `.lnk` or
//! `.url` file is first asked for its icon location (`SHGetFileInfoW`).
#![allow(unsafe_code)] // Win32 shell and GDI calls on handles this module creates and releases (CONTRIBUTING.md rule 9).

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use image::{Rgba, RgbaImage};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW, HBITMAP,
    ReleaseDC,
};
use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumeInformationW};
use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Videos, SHFILEINFOW, SHGFI_ICONLOCATION,
    SHGetFileInfoW, SHGetKnownFolderPath,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO, PrivateExtractIconsW};

use super::picture;
use super::requests::Place;
use super::resolve::ExeIcons;

/// What kind of drive a root such as `E:\` is, for the folder browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveKind {
    Removable,
    Fixed,
    Disc,
    Other,
}

/// Asks Windows what kind of drive `root` (`"E:\\"`) is.
pub fn drive_kind(root: &Path) -> DriveKind {
    let name = wide(root);
    // SAFETY: `name` is a NUL-terminated root path that outlives the call;
    // GetDriveTypeW only reads it and returns a number.
    match unsafe { GetDriveTypeW(name.as_ptr()) } {
        2 => DriveKind::Removable,
        3 => DriveKind::Fixed,
        5 => DriveKind::Disc,
        _ => DriveKind::Other,
    }
}

/// The name the person gave a drive; `None` when it has none.
pub fn volume_label(root: &Path) -> Option<String> {
    let name = wide(root);
    let mut label = [0u16; 64];
    // SAFETY: `name` is a NUL-terminated root path and `label` a buffer of the
    // length given; both outlive the call. The other outputs may be null.
    let ok = unsafe {
        GetVolumeInformationW(
            name.as_ptr(),
            label.as_mut_ptr(),
            label.len() as u32,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            0,
        )
    };
    let end = label.iter().position(|c| *c == 0).unwrap_or(label.len());
    let text = String::from_utf16_lossy(&label[..end]).trim().to_string();
    (ok != 0 && !text.is_empty()).then_some(text)
}

/// Where one of the person's own folders is (it may have been moved, to
/// OneDrive for one).
pub fn known_folder(place: Place) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let id = match place {
        Place::Last => return None,
        Place::Videos => &FOLDERID_Videos,
        Place::Music => &FOLDERID_Music,
        Place::Pictures => &FOLDERID_Pictures,
        Place::Downloads => &FOLDERID_Downloads,
    };
    let mut text: *mut u16 = null_mut();
    // SAFETY: `id` is a static GUID, no token means this person, and `text` is
    // a valid place for the pointer Windows allocates.
    let result = unsafe { SHGetKnownFolderPath(id, 0, null_mut(), &mut text) };
    let path = (result == 0 && !text.is_null()).then(|| {
        // SAFETY: on success `text` is a NUL-terminated string, valid until it is freed below.
        let wide = unsafe {
            let length = (0..).take_while(|i| *text.add(*i) != 0).count();
            std::slice::from_raw_parts(text, length)
        };
        PathBuf::from(std::ffi::OsString::from_wide(wide))
    });
    // SAFETY: the pointer came from SHGetKnownFolderPath (null is allowed) and is freed once.
    unsafe { CoTaskMemFree(text.cast()) };
    path
}

/// Icons larger than this are not real program icons.
const MAX_ICON_SIDE: i32 = 1024;

/// The .exe reader used by the daemon and `launcherctl` on Windows.
pub struct WindowsExeIcons;

impl ExeIcons for WindowsExeIcons {
    fn extract(&self, path: &Path) -> Result<RgbaImage, String> {
        extract_icon(path)
    }
}

/// Reads the largest icon of a program, a DLL or a shortcut's target.
pub fn extract_icon(path: &Path) -> Result<RgbaImage, String> {
    if !path.is_file() {
        return Err(format!("{} was not found", path.display()));
    }
    let (file, index) = icon_location(path);
    for size in [256, 48] {
        if let Some(icon) = OwnedIcon::extract(&file, index, size)
            && let Ok(picture) = icon.to_rgba()
            && !picture::is_blank(&picture)
        {
            return Ok(picture);
        }
    }
    Err(format!("{} has no icon that could be read", path.display()))
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

/// For a shortcut: the file and index its icon comes from. Anything else: itself, index 0.
fn icon_location(path: &Path) -> (PathBuf, i32) {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    if ext != "lnk" && ext != "url" {
        return (path.to_path_buf(), 0);
    }
    let name = wide(path);
    let mut info = SHFILEINFOW::default();
    // SAFETY: SHGetFileInfoW resolves shortcuts through COM, which needs this
    // thread initialised; every successful CoInitializeEx is paired below.
    let com = unsafe { CoInitializeEx(std::ptr::null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32) };
    // SAFETY: `name` is NUL-terminated and outlives the call; `info` is a
    // writable SHFILEINFOW whose size is passed. SHGFI_ICONLOCATION returns no
    // handle, so nothing needs releasing.
    let ok = unsafe {
        SHGetFileInfoW(name.as_ptr(), 0, &mut info, std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_ICONLOCATION)
    };
    if com >= 0 {
        // SAFETY: balances the successful CoInitializeEx above on this thread.
        unsafe { CoUninitialize() };
    }
    let len = info.szDisplayName.iter().position(|&c| c == 0).unwrap_or(info.szDisplayName.len());
    let location = String::from_utf16_lossy(&info.szDisplayName[..len]);
    if ok == 0 || location.trim().is_empty() {
        return (path.to_path_buf(), 0);
    }
    (PathBuf::from(expand_env(&location)), info.iIcon)
}

/// `%SystemRoot%\x.dll` -> `C:\Windows\x.dll`. Unknown names stay as written.
fn expand_env(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(value) if !name.is_empty() => out.push_str(&value),
                    _ => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// An icon handle destroyed when dropped.
struct OwnedIcon(HICON);

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        // SAFETY: the handle came from PrivateExtractIconsW, is owned only by
        // this value and is destroyed exactly once.
        unsafe { DestroyIcon(self.0) };
    }
}

/// The colour and mask bitmaps GetIconInfo creates; the caller must delete them.
struct OwnedBitmap(HBITMAP);

impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: GetIconInfo created this bitmap for us; it is deleted once.
            unsafe { DeleteObject(self.0) };
        }
    }
}

impl OwnedIcon {
    fn extract(file: &Path, index: i32, size: i32) -> Option<OwnedIcon> {
        let name = wide(file);
        let mut icon: HICON = null_mut();
        let mut id = 0u32;
        // SAFETY: `name` is NUL-terminated and outlives the call; one icon is
        // asked for, into one HICON slot and one ID slot.
        let count = unsafe { PrivateExtractIconsW(name.as_ptr(), index, size, size, &mut icon, &mut id, 1, 0) };
        (count != 0 && count != u32::MAX && !icon.is_null()).then_some(OwnedIcon(icon))
    }

    fn to_rgba(&self) -> Result<RgbaImage, String> {
        let mut info = ICONINFO::default();
        // SAFETY: self.0 is a live icon handle; `info` is a writable ICONINFO.
        if unsafe { GetIconInfo(self.0, &mut info) } == 0 {
            return Err("the icon could not be read".into());
        }
        let color = OwnedBitmap(info.hbmColor);
        let mask = OwnedBitmap(info.hbmMask);
        if color.0.is_null() {
            return Err("black-and-white icons are not read".into());
        }
        let mut bitmap = BITMAP::default();
        // SAFETY: color.0 is a live bitmap; `bitmap` is a writable BITMAP whose size is passed.
        let got = unsafe {
            GetObjectW(color.0, std::mem::size_of::<BITMAP>() as i32, (&mut bitmap as *mut BITMAP).cast::<c_void>())
        };
        let (w, h) = (bitmap.bmWidth, bitmap.bmHeight);
        if got == 0 || !(1..=MAX_ICON_SIDE).contains(&w) || !(1..=MAX_ICON_SIDE).contains(&h) {
            return Err("the icon has an unexpected size".into());
        }
        let mut bgra = dib_bits(color.0, w, h)?;
        // Old icons have no alpha channel: the mask says which pixels are clear.
        if bgra.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
            let mask_bits = dib_bits(mask.0, w, h)?;
            for (px, m) in bgra.as_chunks_mut::<4>().0.iter_mut().zip(mask_bits.as_chunks::<4>().0) {
                px[3] = if m[0] == 0 { 255 } else { 0 };
            }
        }
        let mut out = RgbaImage::new(w as u32, h as u32);
        for (dst, src) in out.pixels_mut().zip(bgra.as_chunks::<4>().0) {
            *dst = Rgba([src[2], src[1], src[0], src[3]]);
        }
        Ok(out)
    }
}

/// A bitmap's pixels as top-down 32-bit BGRA.
fn dib_bits(bitmap: HBITMAP, w: i32, h: i32) -> Result<Vec<u8>, String> {
    let mut buffer = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: a null window asks for the screen's device context, released below.
    let dc = unsafe { GetDC(null_mut()) };
    if dc.is_null() {
        return Err("the screen could not be used to read the icon".into());
    }
    // SAFETY: `buffer` holds exactly w x h 32-bit pixels, which is what `bmi`
    // describes (top-down, no palette); `bitmap` is live and not selected into
    // any device context; `dc` is valid until ReleaseDC.
    let lines =
        unsafe { GetDIBits(dc, bitmap, 0, h as u32, buffer.as_mut_ptr().cast::<c_void>(), &mut bmi, DIB_RGB_COLORS) };
    // SAFETY: releases the device context taken above, once.
    unsafe { ReleaseDC(null_mut(), dc) };
    if lines != h {
        return Err("the icon's pixels could not be read".into());
    }
    Ok(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_explorer_icon() {
        let windir = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        let picture = extract_icon(&Path::new(&windir).join("explorer.exe")).unwrap();
        assert!(picture.width() >= 32, "{}", picture.width());
        assert!(!picture::is_blank(&picture));
        assert!(picture.pixels().any(|p| p.0[3] == 0), "the corners of a program icon are clear");
    }

    #[test]
    fn missing_file_is_a_plain_error() {
        assert!(extract_icon(Path::new("C:\\does\\not\\exist.exe")).unwrap_err().contains("was not found"));
    }

    #[test]
    fn environment_names_are_expanded() {
        let windir = std::env::var("SystemRoot").unwrap();
        assert_eq!(expand_env("%SystemRoot%\\a.dll"), format!("{windir}\\a.dll"));
        assert_eq!(expand_env("%NOT_A_VAR_X9%\\a"), "%NOT_A_VAR_X9%\\a");
        assert_eq!(expand_env("50% off"), "50% off");
    }
}
