//! Calls into the operating system. Unsafe code lives only in the Windows
//! module (CONTRIBUTING.md rule 9). Linux reads `/proc`; what it has no safe call for
//! does nothing there.

#[cfg(windows)]
mod windows;

/// Prints go to the console that started us, if any (a GUI-subsystem build
/// has none of its own). True when one was attached.
pub fn attach_parent_console() -> bool {
    #[cfg(windows)]
    return windows::attach_parent_console();
    #[cfg(not(windows))]
    false
}

/// The system's fonts that draw emoji and symbols in one colour (the text's),
/// tried before the colour emoji font (`crate::fonts`).
pub fn symbol_fonts() -> &'static [&'static str] {
    #[cfg(windows)]
    return &["Segoe UI Symbol"];
    #[cfg(not(windows))]
    &["Noto Sans Symbols2", "Noto Sans Symbols 2", "Noto Sans Symbols", "Symbola", "DejaVu Sans"]
}

/// A writing system and the system's fonts that draw it, best first.
pub struct ScriptFonts {
    /// ISO 15924 code, as fontique and HarfBuzz name scripts.
    pub script: [u8; 4],
    /// In words, for the `MISSING:` line.
    pub name: &'static str,
    pub families: &'static [&'static str],
}

/// The fonts each non-Latin script falls back to (`crate::fonts`), after the
/// one the system itself picks; entries for the same script add up in order.
/// All ship with Windows; a trimmed system (Tiny10) may lack some, and any one
/// of an entry present is enough. Han lists the Chinese fonts first: the
/// system's pick for Han without a language can be a Japanese font (Yu Gothic
/// UI on an English Windows 11), which lacks simplified Chinese characters.
pub fn script_fonts() -> &'static [ScriptFonts] {
    #[cfg(windows)]
    return WINDOWS_SCRIPT_FONTS;
    #[cfg(not(windows))]
    LINUX_SCRIPT_FONTS
}

#[cfg(windows)]
const WINDOWS_SCRIPT_FONTS: &[ScriptFonts] = &[
    ScriptFonts { script: *b"Hani", name: "Chinese", families: &["Microsoft YaHei", "Microsoft JhengHei", "SimSun"] },
    ScriptFonts { script: *b"Hani", name: "Japanese", families: &["Yu Gothic", "Meiryo", "MS Gothic"] },
    ScriptFonts { script: *b"Hani", name: "Korean", families: &["Malgun Gothic"] },
    ScriptFonts {
        script: *b"Hira",
        name: "Japanese",
        families: &["Yu Gothic", "Meiryo", "MS Gothic", "Microsoft YaHei"],
    },
    ScriptFonts {
        script: *b"Kana",
        name: "Japanese",
        families: &["Yu Gothic", "Meiryo", "MS Gothic", "Microsoft YaHei"],
    },
    ScriptFonts { script: *b"Hang", name: "Korean", families: &["Malgun Gothic", "Gulim"] },
    ScriptFonts { script: *b"Thai", name: "Thai", families: &["Leelawadee UI", "Leelawadee", "Tahoma"] },
    ScriptFonts { script: *b"Arab", name: "Arabic", families: &["Segoe UI", "Tahoma", "Arial"] },
    ScriptFonts { script: *b"Hebr", name: "Hebrew", families: &["Segoe UI", "Tahoma", "Arial"] },
    ScriptFonts { script: *b"Deva", name: "Hindi", families: &["Nirmala UI", "Mangal"] },
    ScriptFonts { script: *b"Beng", name: "Bengali", families: &["Nirmala UI", "Vrinda"] },
    ScriptFonts { script: *b"Taml", name: "Tamil", families: &["Nirmala UI", "Latha"] },
    ScriptFonts { script: *b"Cyrl", name: "Cyrillic", families: &["Segoe UI", "Arial", "Tahoma"] },
    ScriptFonts { script: *b"Grek", name: "Greek", families: &["Segoe UI", "Arial", "Tahoma"] },
    ScriptFonts { script: *b"Armn", name: "Armenian", families: &["Segoe UI", "Sylfaen"] },
    ScriptFonts { script: *b"Geor", name: "Georgian", families: &["Segoe UI", "Sylfaen"] },
    ScriptFonts { script: *b"Ethi", name: "Amharic", families: &["Ebrima", "Nyala"] },
];

/// The same for Linux: Noto, which most systems install, then common others.
#[cfg(not(windows))]
const LINUX_SCRIPT_FONTS: &[ScriptFonts] = &[
    ScriptFonts {
        script: *b"Hani",
        name: "Chinese",
        families: &[
            "Noto Sans CJK SC",
            "Noto Sans CJK TC",
            "Noto Serif CJK SC",
            "WenQuanYi Zen Hei",
            "WenQuanYi Micro Hei",
        ],
    },
    ScriptFonts { script: *b"Hani", name: "Japanese", families: &["Noto Sans CJK JP", "IPAexGothic", "VL Gothic"] },
    ScriptFonts { script: *b"Hani", name: "Korean", families: &["Noto Sans CJK KR", "NanumGothic"] },
    ScriptFonts { script: *b"Hira", name: "Japanese", families: &["Noto Sans CJK JP", "IPAexGothic", "VL Gothic"] },
    ScriptFonts { script: *b"Kana", name: "Japanese", families: &["Noto Sans CJK JP", "IPAexGothic", "VL Gothic"] },
    ScriptFonts { script: *b"Hang", name: "Korean", families: &["Noto Sans CJK KR", "NanumGothic"] },
    ScriptFonts { script: *b"Thai", name: "Thai", families: &["Noto Sans Thai", "Loma", "Garuda"] },
    ScriptFonts {
        script: *b"Arab",
        name: "Arabic",
        families: &["Noto Sans Arabic", "Noto Naskh Arabic", "DejaVu Sans"],
    },
    ScriptFonts { script: *b"Hebr", name: "Hebrew", families: &["Noto Sans Hebrew", "DejaVu Sans"] },
    ScriptFonts { script: *b"Deva", name: "Hindi", families: &["Noto Sans Devanagari", "Lohit Devanagari"] },
    ScriptFonts { script: *b"Beng", name: "Bengali", families: &["Noto Sans Bengali", "Lohit Bengali"] },
    ScriptFonts { script: *b"Taml", name: "Tamil", families: &["Noto Sans Tamil", "Lohit Tamil"] },
    ScriptFonts { script: *b"Cyrl", name: "Cyrillic", families: &["Noto Sans", "DejaVu Sans", "Liberation Sans"] },
    ScriptFonts { script: *b"Grek", name: "Greek", families: &["Noto Sans", "DejaVu Sans", "Liberation Sans"] },
    ScriptFonts { script: *b"Armn", name: "Armenian", families: &["Noto Sans Armenian", "DejaVu Sans"] },
    ScriptFonts { script: *b"Geor", name: "Georgian", families: &["Noto Sans Georgian", "DejaVu Sans"] },
    ScriptFonts { script: *b"Ethi", name: "Amharic", families: &["Noto Sans Ethiopic", "Abyssinica SIL"] },
];

/// Hidden behind an app (plan §3.3): give memory back to the system: the
/// room the heap keeps for freed blocks, then the working set.
pub fn trim_memory() {
    #[cfg(windows)]
    {
        release_heap();
        windows::trim_working_set();
    }
}

/// Gives the room of freed heap blocks back to the system (committed memory
/// the heap kept for later). False when the system refused or has no such call.
pub fn release_heap() -> bool {
    #[cfg(windows)]
    return windows::release_heap();
    #[cfg(not(windows))]
    false
}

/// Starts playing a WAV file held in memory and returns at once; it replaces
/// the one still playing. False when there is nothing to play it on.
pub fn play_wav(wav: &'static [u8]) -> bool {
    #[cfg(windows)]
    return windows::play_wav(wav);
    #[cfg(target_arch = "wasm32")]
    return launcher_core::host::play_wav(wav);
    #[cfg(not(any(windows, target_arch = "wasm32")))]
    {
        let _ = wav;
        false
    }
}

/// This process's memory in bytes: (working set, committed private bytes).
/// The soak test logs both.
pub fn memory() -> Option<(usize, usize)> {
    #[cfg(windows)]
    return windows::memory();
    #[cfg(not(windows))]
    memory_of(&std::fs::read_to_string("/proc/self/status").ok()?)
}

/// Resident memory, and the part that is only this process's own (also when
/// it was moved out to the disk).
#[cfg(not(windows))]
fn memory_of(status: &str) -> Option<(usize, usize)> {
    let kb = |name: &str| {
        let line = status.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))?;
        line.trim().strip_suffix("kB")?.trim().parse::<usize>().ok()
    };
    Some((kb("VmRSS")? * 1024, (kb("RssAnon")? + kb("VmSwap").unwrap_or(0)) * 1024))
}

#[cfg(all(test, not(windows)))]
mod tests {
    #[test]
    fn memory_is_read_from_the_systems_page() {
        let page = "Name:\ttenfoot\nVmRSS:\t   52000 kB\nRssAnon:\t   30000 kB\nVmSwap:\t    1000 kB\n";
        assert_eq!(super::memory_of(page), Some((52_000 * 1024, 31_000 * 1024)));
        assert!(super::memory().unwrap().0 > 1_000_000);
    }
}

/// The process heap in bytes: (in use, committed). Every heap block of the
/// window is there: Rust's allocator and the Windows libraries both use it.
/// The memory test and the soak tell a leak (in use keeps rising) from a heap
/// that keeps freed room committed (committed above in use).
pub fn heap() -> Option<(usize, usize)> {
    #[cfg(windows)]
    return windows::heap();
    #[cfg(not(windows))]
    None
}

/// The memory this process has committed, in bytes (the pack self-check's cap).
#[cfg(feature = "shell-packs")]
pub fn private_memory() -> Option<usize> {
    memory().map(|(_, private)| private)
}

/// A hard cap on this process's committed memory (the pack self-check runs
/// in a process of its own). False when it could not be set.
#[cfg(feature = "shell-packs")]
pub fn cap_memory(bytes: usize) -> bool {
    #[cfg(windows)]
    return windows::cap_memory(bytes);
    #[cfg(not(windows))]
    {
        let _ = bytes;
        false
    }
}
