use std::path::Path;

fn repo_file(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(path)).unwrap_or_else(|err| panic!("read {path}: {err}"))
}

#[test]
fn desktop_appstream_icon_and_screenshot_are_consistent() {
    let app_id = "io.github.yshngg.cosmic-planify";
    let desktop = repo_file("data/io.github.yshngg.cosmic-planify.desktop");
    assert!(desktop.contains("Name=Cosmic Planify"));
    assert!(desktop.contains(&format!("Icon={app_id}")));
    assert!(desktop.contains("Exec=cosmic-planify %u"));
    assert!(desktop.contains("Categories=Utility;Office;"));

    let metainfo = repo_file("data/io.github.yshngg.cosmic-planify.metainfo.xml");
    assert!(metainfo.contains(&format!("<id>{app_id}</id>")));
    assert!(metainfo.contains("<project_license>GPL-3.0-or-later</project_license>"));
    assert!(metainfo.contains("<release version=\"0.1.0\""));
    assert!(metainfo.contains("data/screenshots/main.png"));
    assert!(metainfo.contains(&format!("{app_id}.desktop")));

    let icon = repo_file(&format!("data/icons/hicolor/scalable/apps/{app_id}.svg"));
    assert!(icon.contains("<svg"));
    assert!(icon.contains("linearGradient"));

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let screenshot = root.join("data/screenshots/main.png");
    let bytes = std::fs::read(&screenshot).expect("screenshot png");
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");

    let flatpak = repo_file("build-aux/flatpak/io.github.yshngg.cosmic-planify.yml");
    assert!(flatpak.contains(&format!("app-id: {app_id}")));
    assert!(flatpak.contains("cosmic-planify"));
    assert!(flatpak.contains("cargo-sources.json"));
    let cargo_sources = repo_file("build-aux/flatpak/cargo-sources.json");
    let sources: serde_json::Value = serde_json::from_str(&cargo_sources).unwrap();
    assert!(sources.as_array().is_some_and(|items| !items.is_empty()));

    let po_es = repo_file("po/es.po");
    assert!(po_es.contains("msgid \"Inbox\""));
    assert!(po_es.contains("msgstr \"Bandeja de entrada\""));
    assert!(po_es.contains("msgid \"Subtasks\""));

    let pot = repo_file("po/cosmic-planify.pot");
    assert!(pot.contains("msgid \"Subtasks\""));
    assert!(pot.contains("msgid \"Choose File...\""));
    assert!(pot.contains("msgid \"Manage Projects\""));
    assert!(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/sync_po.pl").exists()
    );
}
