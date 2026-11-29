//! Embeds the Windows application manifest: elevation, per-monitor DPI awareness,
//! long paths and the Common Controls v6 dependency (needed by native dialogs).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    use embed_manifest::manifest::{DpiAwareness, ExecutionLevel};
    use embed_manifest::{embed_manifest, new_manifest};
    embed_manifest(
        new_manifest("TuneKit")
            .requested_execution_level(ExecutionLevel::RequireAdministrator)
            .dpi_awareness(DpiAwareness::PerMonitorV2)
            .long_path_aware(embed_manifest::manifest::Setting::Enabled),
    )
    .expect("unable to embed manifest");
}
