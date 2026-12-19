//! Theme codes and per-shell looks in Themes, driven like the remote on the
//! offline link (which keeps each shell's skin and settings, and a few sample
//! code files, as the daemon would):
//!
//! - A look's own settings apply at once and reach its home screen; each look
//!   keeps its own colours and settings when you switch away and back.
//! - "Reset <look> to how it comes" resets that look only.
//! - Export shows a `TVL2-` code that reads back; "Save to a file" lists it.
//! - Import from a file: a good code is used, one with hard-to-read colours is
//!   used with the contrast raised and says so, a file that is not a code is
//!   refused in plain words. A typed damaged code and an out-of-range code
//!   are refused, never applied.
//!
//!   cargo test -p tenfoot-ui --test theme_codes
//!   cargo test -p tenfoot-ui --test theme_codes -- --ignored   # pictures at 1x and 2x text
//!
//! Pictures go to `shots/slint/theme-codes/`, or to `TENFOOT_SHOTS_DIR` when set.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use launcher_core::protocol::{Action, ThemeRequest, UiMessage};
use launcher_core::skin::HexColor;
use launcher_core::theme::share::{self, CONTRAST_NOTE, SharedLook};
use slint::{ComponentHandle, Model};
use tenfoot_ui::app::AppRc;
use tenfoot_ui::{LavenderState, LivingRoomState, Nav, ThemesState};

#[test]
fn theme_codes() {
    common::init();
    let app = common::app();
    settings_apply_at_once_and_each_look_keeps_its_own(&app);
    reset_touches_one_look(&app);
    export_shows_a_short_code_and_saves_a_file(&app);
    files_bring_looks_or_say_why_not(&app);
    typed_codes_are_checked(&app);
}

// ----- Helpers -----

fn choose(app: &AppRc, id: &str) {
    assert!(common::focus(app, id), "{id} can take the focus");
    app.borrow_mut().action(Action::Ok);
    common::settle();
}

fn themes(app: &AppRc, view: &str, text: f64) {
    common::show(app, "themes", view, common::display(false, text));
}

/// Reads or sets something on the Themes screen's state.
fn get<R>(app: &AppRc, f: impl FnOnce(&ThemesState) -> R) -> R {
    let a = app.borrow();
    f(&a.ui().global::<ThemesState>())
}

fn files(app: &AppRc) -> Vec<String> {
    get(app, |s| s.get_code_files()).iter().map(|s| s.to_string()).collect()
}

fn file_id(app: &AppRc, name: &str) -> String {
    let i = files(app).iter().position(|f| f == name).unwrap_or_else(|| panic!("{name} in {:?}", files(app)));
    format!("themes-file-{i}")
}

fn shell_settings_sent(app: &AppRc) -> Vec<(String, BTreeMap<String, String>)> {
    app.borrow()
        .sent()
        .into_iter()
        .filter_map(|m| match m {
            UiMessage::ShellSettings { shell, options } => Some((shell, options)),
            _ => None,
        })
        .collect()
}

// ----- The parts -----

fn settings_apply_at_once_and_each_look_keeps_its_own(app: &AppRc) {
    themes(app, "options", 1.0);
    assert_eq!(app.borrow().focused().as_deref(), Some("themes-opt-row-names-show"));
    assert_eq!(get(app, |s| s.get_shell_name()), "Living Room");
    choose(app, "themes-opt-row-names-hide");
    let sent = shell_settings_sent(app);
    assert_eq!(sent.last().map(|(s, o)| (s.as_str(), o["row-names"].as_str())), Some(("living-room", "hide")));
    assert_eq!(get(app, |s| s.get_options_status()), "Saved. Row names: Hidden.");
    assert!(!app.borrow().ui().global::<LivingRoomState>().get_row_names(), "the home screen hides them at once");

    // A colour of the Living Room's own, used at once (the skin's: the Themes
    // screen itself draws in the Neutral system palette).
    choose(app, "themes-role-background");
    choose(app, "themes-swatch-3");
    let saved = app.borrow().ui().global::<tenfoot_ui::Tokens>().get_skin_color_background();

    // Away to Lavender: its own colours, its own setting.
    choose(app, "themes-shell-lavender");
    assert_eq!(app.borrow().home_screen(), "lavender");
    assert_eq!(get(app, |s| s.get_shell_name()), "Lavender");
    assert!(common::focus(app, "themes-opt-name-off"));
    choose(app, "themes-opt-name-on");
    assert!(app.borrow().ui().global::<LavenderState>().get_show_name());
    assert_ne!(app.borrow().ui().global::<tenfoot_ui::Tokens>().get_skin_color_background(), saved);

    // And back: the Living Room's colour and setting come back.
    choose(app, "themes-shell-living-room");
    assert_eq!(app.borrow().home_screen(), "living-room");
    assert_eq!(app.borrow().ui().global::<tenfoot_ui::Tokens>().get_skin_color_background(), saved);
    assert!(!app.borrow().ui().global::<LivingRoomState>().get_row_names());
    let rows = get(app, |s| s.get_options());
    assert_eq!(rows.row_data(0).map(|r| r.value.to_string()).as_deref(), Some("hide"));
}

fn reset_touches_one_look(app: &AppRc) {
    themes(app, "", 1.0);
    choose(app, "themes-reset");
    assert!(app.borrow().sent().contains(&UiMessage::Theme(ThemeRequest::ResetShell { shell: "living-room".into() })));
    assert!(
        get(app, |s| s.get_status()).starts_with("Living Room is back to how it comes"),
        "{}",
        get(app, |s| s.get_status())
    );
    assert!(app.borrow().ui().global::<LivingRoomState>().get_row_names());
    // Lavender keeps its name on.
    choose(app, "themes-shell-lavender");
    assert!(app.borrow().ui().global::<LavenderState>().get_show_name());
    choose(app, "themes-reset");
    assert!(!app.borrow().ui().global::<LavenderState>().get_show_name());
    choose(app, "themes-shell-living-room");
}

fn export_shows_a_short_code_and_saves_a_file(app: &AppRc) {
    themes(app, "share", 1.0);
    choose(app, "themes-export");
    let code = get(app, |s| s.get_code()).to_string();
    assert!(code.starts_with("TVL2-") && code.len() < 60, "{code}");
    assert_eq!(share::read_code(&code).map(|r| r.look.skin.shell), Ok("living-room".to_string()));
    assert_eq!(app.borrow().focused().as_deref(), Some("themes-copy"), "the code comes into view");
    choose(app, "themes-export-file");
    assert_eq!(files(app).first().map(String::as_str), Some("living-room.txt"));
    assert!(get(app, |s| s.get_export_status()).contains("living-room.txt"), "{}", get(app, |s| s.get_export_status()));
}

fn files_bring_looks_or_say_why_not(app: &AppRc) {
    themes(app, "files", 1.0);
    assert!(get(app, |s| s.get_codes_folder()).contains("theme-codes"));

    let id = file_id(app, "grandmas-lavender.txt");
    choose(app, &id);
    assert_eq!(app.borrow().home_screen(), "lavender");
    assert_eq!(get(app, |s| s.get_files_status()), "The look \"Grandma's lavender\" is in use.");
    assert!(!get(app, |s| s.get_files_warning()));
    assert!(app.borrow().ui().global::<LavenderState>().get_show_name(), "its setting came with it");

    let id = file_id(app, "dim-room.txt");
    choose(app, &id);
    assert_eq!(app.borrow().home_screen(), "one-row");
    let said = get(app, |s| s.get_files_status()).to_string();
    assert!(said.contains(CONTRAST_NOTE), "{said}");
    assert!(get(app, |s| s.get_files_warning()));
    let (text, bg) = {
        let a = app.borrow();
        let tokens = a.ui().global::<tenfoot_ui::Tokens>();
        (tokens.get_skin_color_text(), tokens.get_skin_color_background())
    };
    assert!(common::appearance::contrast(rgb(text), rgb(bg)) >= 7.0, "the text is readable");

    let id = file_id(app, "shopping-list.txt");
    choose(app, &id);
    assert!(get(app, |s| s.get_files_status()).starts_with("This is not a theme code"));
    assert!(get(app, |s| s.get_files_warning()));
    assert_eq!(app.borrow().home_screen(), "one-row", "nothing changed");
    choose(app, "themes-shell-living-room");
}

fn rgb(c: slint::Color) -> [u8; 3] {
    [c.red(), c.green(), c.blue()]
}

fn typed_codes_are_checked(app: &AppRc) {
    themes(app, "share", 1.0);
    let before = app.borrow().ui().global::<tenfoot_ui::Tokens>().get_skin_color_background();
    get(app, |s| s.set_pasted("TVL2-ABCDE-FGHJK-MNPQR".into()));
    choose(app, "themes-import");
    assert!(get(app, |s| s.get_share_warning()));
    assert!(get(app, |s| s.get_share_status()).contains("damaged"), "{}", get(app, |s| s.get_share_status()));

    get(app, |s| s.set_pasted(out_of_range().as_str().into()));
    choose(app, "themes-import");
    assert!(
        get(app, |s| s.get_share_status()).starts_with("This theme cannot be used"),
        "{}",
        get(app, |s| s.get_share_status())
    );
    assert_eq!(app.borrow().ui().global::<tenfoot_ui::Tokens>().get_skin_color_background(), before, "never applied");

    // A good one, typed in lower case without dashes.
    let mut skin = launcher_core::theme::safe_skin("lavender");
    skin.name = "Bright".into();
    skin.colors.accent = HexColor::parse("#ffe08a").unwrap();
    let code = share::encode_look(&SharedLook { skin, options: BTreeMap::new(), pack_hint: None }).unwrap();
    let typed = format!("tvl2-{}", code[5..].replace('-', "").to_lowercase());
    get(app, |s| s.set_pasted(typed.as_str().into()));
    choose(app, "themes-import");
    assert_eq!(get(app, |s| s.get_share_status()), "The look \"Bright\" is in use.");
    assert_eq!(app.borrow().home_screen(), "lavender");

    // A code made for Reactor, removed on 9 December 2026: the Living Room's
    // own look, and a sentence that says why.
    get(app, |s| s.set_pasted(json_code(br#"{"s":"reactor","o":{"glow":"off"}}"#).as_str().into()));
    choose(app, "themes-import");
    let said = get(app, |s| s.get_share_status()).to_string();
    assert!(said.contains(share::REMOVED_NOTE), "{said}");
    assert_eq!(app.borrow().home_screen(), "living-room");
    choose(app, "themes-shell-living-room");
}

/// A code whose text is 9 times the size: refused.
fn out_of_range() -> String {
    json_code(br#"{"s":"living-room","p":{"t":9}}"#)
}

/// A `TVL2-` code of any JSON, with its checksum.
fn json_code(json: &[u8]) -> String {
    let mut bytes = vec![0u8];
    bytes.extend_from_slice(json);
    bytes.extend_from_slice(&crc32(json).to_be_bytes());
    format!("TVL2-{}", base32(&bytes))
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffff_u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn base32(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let (mut out, mut buffer, mut bits) = (String::new(), 0u32, 0u32);
    for &b in bytes {
        buffer = (buffer << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((buffer >> bits) & 31) as usize] as char);
        }
        buffer &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(ALPHABET[((buffer << (5 - bits)) & 31) as usize] as char);
    }
    out
}

// ----- Pictures -----

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn pictures() {
    common::init();
    let out = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/theme-codes"));
    std::fs::create_dir_all(&out).expect("the pictures folder");
    let app = common::app();
    let save = |name: &str| {
        common::settle();
        let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
        let file = std::fs::File::create(out.join(format!("{name}.png"))).expect("the file");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().and_then(|mut w| w.write_image_data(buf.as_bytes())).expect("written");
        // The window is not managed here, so a notice would stay up for every later picture.
        app.borrow().ui().global::<Nav>().set_notice("".into());
    };
    for (scale, text) in [("1x", 1.0), ("2x", 2.0)] {
        // The look's own settings.
        themes(&app, "options", text);
        save(&format!("options-{scale}"));
        choose(&app, "themes-opt-row-names-hide");
        save(&format!("options-changed-{scale}"));

        // Export: the code, then saved to a file.
        themes(&app, "share", text);
        choose(&app, "themes-export");
        save(&format!("export-{scale}"));
        choose(&app, "themes-export-file");
        save(&format!("export-file-{scale}"));

        // A typed code that is damaged: refused.
        get(&app, |s| s.set_pasted("TVL2-ABCDE-FGHJK-MNPQR".into()));
        choose(&app, "themes-import");
        save(&format!("import-refused-{scale}"));
        get(&app, |s| s.set_pasted(out_of_range().as_str().into()));
        choose(&app, "themes-import");
        save(&format!("import-out-of-range-{scale}"));

        // Files: a good code, one Tenfoot corrects, and not a code.
        themes(&app, "files", text);
        save(&format!("files-{scale}"));
        let id = file_id(&app, "grandmas-lavender.txt");
        choose(&app, &id);
        save(&format!("import-good-{scale}"));
        let id = file_id(&app, "dim-room.txt");
        choose(&app, &id);
        save(&format!("import-corrected-{scale}"));
        let id = file_id(&app, "shopping-list.txt");
        choose(&app, &id);
        save(&format!("import-not-a-code-{scale}"));

        // Reset the look in use, then back to the Living Room's own.
        choose(&app, "themes-reset");
        save(&format!("reset-{scale}"));
        choose(&app, "themes-shell-living-room");
        choose(&app, "themes-reset");
        app.borrow_mut().action(Action::Home);
        common::settle();
    }

    // Each shell's setting on its home screen.
    let shots: [(&str, &str, &str); 3] = [
        ("living-room", "themes-opt-row-names-hide", "home-living-room-no-row-names"),
        ("one-row", "themes-opt-row-names-hide", "home-one-row-no-row-names"),
        ("lavender", "themes-opt-name-on", "home-lavender-name"),
    ];
    for (shell, option, name) in shots {
        themes(&app, "", 1.0);
        if app.borrow().home_screen() != shell {
            choose(&app, &format!("themes-shell-{shell}"));
        }
        choose(&app, option);
        app.borrow_mut().action(Action::Home);
        common::settle();
        save(name);
    }
}
