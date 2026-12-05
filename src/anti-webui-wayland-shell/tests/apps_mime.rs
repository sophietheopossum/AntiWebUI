//! The kinds of file applications open (`Application::mime_types`), from `.desktop` files in
//! directories of the test's own: what a settings window offers for a kind of file, and what the
//! data home's files hide of the system's. Run with `--features apps`. One test in this binary, as
//! `apps()` reads the environment the first time it is called.

#![cfg(target_os = "linux")]
#![cfg(feature = "apps")]

use anti_webui_wayland_shell::apps;
use std::path::Path;
use std::time::{Duration, Instant};

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn entry(name: &str, extra: &str) -> String {
    format!("[Desktop Entry]\nType=Application\nName={name}\nExec=true\n{extra}\n")
}

#[test]
fn the_data_homes_file_hides_the_systems_whatever_it_says_and_types_are_kept() {
    let root = std::env::temp_dir().join(format!("anti-webui-apps-mime-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (home, system) = (root.join("home"), root.join("system"));
    // SAFETY: one test in this binary, before anything reads the environment.
    unsafe {
        std::env::set_var("HOME", &root);
        std::env::set_var("XDG_DATA_HOME", &home);
        std::env::set_var("XDG_DATA_DIRS", &system);
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::set_var("XDG_CURRENT_DESKTOP", "ShojiWM");
        std::env::set_var("LANG", "C");
        std::env::remove_var("LC_ALL");
        std::env::remove_var("LC_MESSAGES");
    }
    let (mine, theirs) = (home.join("applications"), system.join("applications"));
    let text = "MimeType=text/plain;";
    for id in ["hidden", "nodisplay", "untyped", "plain"] {
        write(
            &theirs.join(format!("{id}.desktop")),
            &entry(&format!("System {id}"), text),
        );
    }
    // The data home's: a file that is hidden takes the system's away (the spec's "deleted"), and
    // so does one not to show; one with no types is the application, with none.
    write(&mine.join("hidden.desktop"), &entry("Mine", "Hidden=true"));
    write(
        &mine.join("nodisplay.desktop"),
        &entry("Mine", "NoDisplay=true"),
    );
    write(&mine.join("untyped.desktop"), &entry("Mine untyped", ""));
    // In a folder: its id has the folder's name before it, joined with "-".
    write(
        &theirs.join("kde/sub.desktop"),
        &entry("Sub", "MimeType=inode/directory;x-scheme-handler/https;"),
    );

    let a = apps();
    let end = Instant::now() + Duration::from_secs(5);
    while !a.loaded() {
        assert!(
            Instant::now() < end,
            "timed out waiting for the applications"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(a.get("hidden.desktop").is_none());
    assert!(a.get("nodisplay.desktop").is_none());
    let untyped = a.get("untyped.desktop").unwrap();
    assert_eq!(&*untyped.untranslated_name, "Mine untyped");
    assert!(untyped.mime_types.is_empty());
    assert_eq!(
        *a.get("plain.desktop").unwrap().mime_types,
        ["text/plain".to_owned()]
    );
    let sub = a.get("kde-sub.desktop").unwrap();
    assert_eq!(
        *sub.mime_types,
        [
            "inode/directory".to_owned(),
            "x-scheme-handler/https".to_owned()
        ]
    );
    let ids: Vec<String> = a.all().into_iter().map(|a| a.id).collect();
    assert_eq!(ids, ["untyped.desktop", "kde-sub.desktop", "plain.desktop"]);

    let _ = std::fs::remove_dir_all(&root);
}
