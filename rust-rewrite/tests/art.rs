use rwr_x_core::art::{key, ArtCache};
use std::path::Path;
#[test]
fn original_ship_art_archives_and_invalid_keys() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut art = ArtCache::new(&root);
    let report: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("tools/ship_art/coverage.json")).unwrap(),
    )
    .unwrap();
    let entries = report.as_object().unwrap();
    for name in entries.keys() {
        let selected = art
            .select(name)
            .unwrap_or_else(|| panic!("Missing art: {name}"));
        assert!(selected.name.ends_with(".webp"));
        assert!(!selected.label.is_empty());
        assert_eq!(&selected.bytes[..4], b"RIFF");
        assert_eq!(&selected.bytes[8..12], b"WEBP");
    }
    for name in [
        "",
        "../../aegs",
        "AEGS_../Gladius",
        "FAKE_Test",
        "AEGS_Gladius/",
    ] {
        assert!(art.select(name).is_none());
    }
    assert_eq!(key("AEGS_Gladius").as_deref(), Some("aegs_gladius"));
    assert!(art.select("AEGS_Gladius").is_some());
}
