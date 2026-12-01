//! Embeds the Windows resources: the application icon, version information
//! (shown in Explorer's Details tab, the UAC prompt and SmartScreen) and the
//! manifest (elevation, per-monitor DPI awareness, long paths and the Common
//! Controls v6 dependency needed by native dialogs).

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/tunekit.ico");
    println!("cargo:rerun-if-changed=assets/tunekit.manifest");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }

    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let asset = |name: &str| rc_string(&Path::new(&dir).join("assets").join(name));
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let num = |key: &str| std::env::var(key).unwrap().parse::<u16>().unwrap_or(0);
    let (major, minor, patch) = (
        num("CARGO_PKG_VERSION_MAJOR"),
        num("CARGO_PKG_VERSION_MINOR"),
        num("CARGO_PKG_VERSION_PATCH"),
    );
    let description = std::env::var("CARGO_PKG_DESCRIPTION").unwrap();
    let year = 2026;

    // Generated so the version always matches Cargo.toml. Resource IDs: icon 1
    // (the first icon is the one Explorer shows), manifest 1 (RT_MANIFEST = 24).
    let rc = format!(
        r#"#pragma code_page(65001)
1 ICON "{icon}"
1 24 "{manifest}"

1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEFLAGSMASK 0x3F
FILEFLAGS 0x0
FILEOS 0x40004
FILETYPE 0x1
FILESUBTYPE 0x0
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "CompanyName", "Softhe"
            VALUE "FileDescription", "TuneKit"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "tunekit"
            VALUE "LegalCopyright", "Copyright (c) {year} Softhe. MIT License."
            VALUE "OriginalFilename", "tunekit.exe"
            VALUE "ProductName", "TuneKit"
            VALUE "ProductVersion", "{version}"
            VALUE "Comments", "{description}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#,
        icon = asset("tunekit.ico"),
        manifest = asset("tunekit.manifest"),
    );
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("tunekit.rc");
    std::fs::write(&out, rc).unwrap();
    embed_resource::compile_for(&out, ["tunekit"], embed_resource::NONE)
        .manifest_required()
        .unwrap();
}

/// A path as a resource-script string literal.
fn rc_string(p: &Path) -> String {
    p.display().to_string().replace('\\', "\\\\")
}
