mod common;
use common::seven::{choose, save};
use launcher_core::protocol::UiMessage;

#[test]
fn round_trip_preserves_the_local_code() {
    use launcher_core::backup::{install, prepare, save};
    use launcher_core::config::{Config, ConfigPaths};
    use std::fs;
    let workspace = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots");
    fs::create_dir_all(&workspace).unwrap();
    let root = workspace.join(format!("backup-test-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let source = ConfigPaths::new(root.join("source"));
    let destination = ConfigPaths::new(root.join("destination"));
    source
        .save_config(&Config { admin_code_hash: Some("source-secret".into()), lite: true, ..Default::default() })
        .unwrap();
    destination.save_config(&Config { admin_code_hash: Some("local-secret".into()), ..Default::default() }).unwrap();
    fs::create_dir_all(source.icons_dir().join("custom")).unwrap();
    fs::write(source.icons_dir().join("custom/tile.png"), b"picture").unwrap();
    fs::create_dir(source.root.join("profiles")).unwrap();
    fs::write(source.root.join("profiles/cookies"), b"private").unwrap();
    assert_eq!(save(&source, &root).unwrap(), 2);
    let n = prepare(&destination, &root).unwrap();
    let staged = destination.root.join("restore-in-progress/new/config.json");
    let json = fs::read_to_string(&staged).unwrap();
    assert!(!json.contains("adminCodeHash") && !json.contains("source-secret"));
    fs::remove_file(&staged).unwrap();
    let original = destination.load_config().unwrap();
    assert!(install(&destination, n).is_err());
    assert_eq!(destination.load_config().unwrap(), original);
    let n = prepare(&destination, &root).unwrap();
    install(&destination, n).unwrap();
    let restored = destination.load_config().unwrap();
    assert!(restored.lite);
    assert_eq!(restored.admin_code_hash.as_deref(), Some("local-secret"));
    assert_eq!(fs::read(destination.icons_dir().join("custom/tile.png")).unwrap(), b"picture");
    assert!(!destination.root.join("profiles").exists());
    fs::write(root.join("Tenfoot.zip"), b"broken").unwrap();
    assert!(prepare(&destination, &root).is_err());
    assert_eq!(destination.load_config().unwrap(), restored);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn backup() {
    common::init();
    let app = common::app();
    for home in tenfoot_ui::screens::REGISTRY.iter().filter(|d| d.home) {
        common::set_under(home.id);
        for op in ["restore", "backup"] {
            common::show(&app, "settings", "general", common::display(false, 1.0));
            choose(&app, &format!("general-{op}"));
            choose(&app, "pick-entry-6");
            choose(&app, "pick-ok");
            assert_eq!(app.borrow().focused().as_deref(), Some("backup-cancel"));
            save(&app, &format!("{op}-{}", home.id));
            app.borrow_mut().action(launcher_core::protocol::Action::Back);
            common::settle();
            assert_eq!(app.borrow().focused(), Some(format!("general-{op}")));
            assert!(
                !app.borrow().sent().iter().any(|m| matches!(m, UiMessage::Restore { .. } | UiMessage::Backup { .. }))
            );
        }
    }
    for (id, expected) in [
        ("general-restore", UiMessage::Restore { from: r"D:\".into() }),
        ("general-backup", UiMessage::Backup { to: r"D:\".into() }),
    ] {
        choose(&app, id);
        choose(&app, "pick-entry-6");
        choose(&app, "pick-ok");
        choose(&app, "backup-confirm");
        assert!(app.borrow().sent().contains(&expected));
    }
}
