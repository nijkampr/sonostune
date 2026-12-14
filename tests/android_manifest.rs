//! The Android manifest and what it says about backups. No Android tools needed: the files are read as text.

use std::fs;

fn read(path: &str) -> String {
    fs::read_to_string(format!("{}/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn nothing_of_the_app_is_backed_up_or_moved_to_another_phone() {
    let manifest = read("android/app/src/main/AndroidManifest.xml");
    // Android 11 and older read allowBackup; Android 12 and newer read the extraction rules, and a phone-to-phone transfer
    // ignores allowBackup there
    assert!(manifest.contains("android:allowBackup=\"false\""), "allowBackup stays false");
    assert!(manifest.contains("android:dataExtractionRules=\"@xml/data_extraction_rules\""), "the extraction rules are named in the manifest");

    let rules = read("android/app/src/main/res/xml/data_extraction_rules.xml");
    let section = |name: &str| -> String {
        let open = format!("<{name}>");
        let from = rules.find(&open).unwrap_or_else(|| panic!("no <{name}> in the rules"));
        let to = rules[from..].find(&format!("</{name}>")).unwrap_or_else(|| panic!("<{name}> is not closed"));
        rules[from..from + to].to_string()
    };
    for name in ["cloud-backup", "device-transfer"] {
        let body = section(name);
        for domain in ["root", "file", "database", "sharedpref", "external", "device_root", "device_file", "device_database", "device_sharedpref"] {
            assert!(body.contains(&format!("<exclude domain=\"{domain}\" path=\".\" />")), "{name} does not exclude {domain}");
        }
        assert!(!body.contains("<include"), "{name} includes something");
    }
    // nothing is left outside the two sections that could include anything
    assert!(!rules.contains("<include"), "the rules include something");
}
