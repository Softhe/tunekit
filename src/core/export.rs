//! `.reg` and `.bat` export of the current configuration, so settings can be
//! backed up or replayed on another machine.

use std::fmt::Write;

pub const AFFINITY_SUBPATH: &str = r"\Device Parameters\Interrupt Management\Affinity Policy";
pub const MSI_SUBPATH: &str =
    r"\Device Parameters\Interrupt Management\MessageSignaledInterruptProperties";
pub const IFEO_PATH: &str =
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options";
pub const KERNEL_PATH: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\kernel";

const REG_HEADER: &str = "Windows Registry Editor Version 5.00\r\n\r\n";
/// Batch files are written as UTF-8; switch the console to that code page so
/// non-ASCII paths and names (e.g. `C:\Users\José\...`) reach `reg` intact.
/// The caller's code page is saved first and put back by [`BAT_FOOTER`], since
/// `endlocal` doesn't restore it and a script run from an open Command Prompt
/// would otherwise leave that window on UTF-8. `chcp` prints e.g.
/// "Active code page: 850" (or "Aktive Codepage: 850." in German), so the
/// number is the text between the colon and an optional trailing period.
const BAT_HEADER: &str = "@echo off\r\nsetlocal\r\n\
for /f \"tokens=2 delims=:.\" %%c in ('chcp') do set /a \"TUNEKIT_CP=%%c\" >nul 2>&1\r\n\
chcp 65001 >nul\r\n\r\n";
const BAT_FOOTER: &str = "if defined TUNEKIT_CP chcp %TUNEKIT_CP% >nul 2>&1\r\nendlocal\r\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Reg,
    Bat,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::Reg => "reg",
            Format::Bat => "bat",
        }
    }

    /// `.reg` files are conventionally UTF-16LE with BOM; batch files are ASCII/UTF-8.
    pub fn encode(self, text: &str) -> Vec<u8> {
        match self {
            Format::Reg => {
                let mut out = vec![0xFF, 0xFE];
                for u in text.encode_utf16() {
                    out.extend_from_slice(&u.to_le_bytes());
                }
                out
            }
            Format::Bat => text.as_bytes().to_vec(),
        }
    }
}

/// Little-endian 8-byte affinity mask as `.reg` `hex:` or `reg add` hex digits.
pub fn mask_bytes(mask: u64) -> [u8; 8] {
    mask.to_le_bytes()
}

pub fn mask_from_bytes(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .take(8)
        .enumerate()
        .fold(0u64, |acc, (i, b)| acc | (u64::from(*b) << (8 * i)))
}

fn reg_dword(out: &mut String, name: &str, v: Option<u32>) {
    match v {
        Some(v) => writeln_crlf(out, &format!("\"{name}\"=dword:{v:08x}")),
        None => writeln_crlf(out, &format!("\"{name}\"=-")),
    }
}

fn reg_mask(out: &mut String, name: &str, v: Option<u64>) {
    match v {
        Some(m) => {
            let hex: Vec<_> = mask_bytes(m).iter().map(|b| format!("{b:02x}")).collect();
            writeln_crlf(out, &format!("\"{name}\"=hex:{}", hex.join(",")));
        }
        None => writeln_crlf(out, &format!("\"{name}\"=-")),
    }
}

/// Deletes a value only if it exists: a plain `reg delete` prints an error for every
/// value that is already absent, which makes a successful restore look like a failure.
fn bat_delete_value(out: &mut String, key: &str, name: &str) {
    writeln_crlf(
        out,
        &format!("reg query \"{key}\" /v {name} >nul 2>&1 && reg delete \"{key}\" /v {name} /f"),
    );
}

fn bat_delete_key(out: &mut String, key: &str) {
    writeln_crlf(
        out,
        &format!("reg query \"{key}\" >nul 2>&1 && reg delete \"{key}\" /f"),
    );
}

/// `path` if the key doesn't exist, so that a restore deletes it again if it was
/// created after the export instead of recreating it empty. Only the key itself is
/// ever deleted, never a missing parent: drivers and Windows may create other keys
/// under that parent later, and a restore must not remove them.
pub fn missing_key(path: &str, exists: impl Fn(&str) -> bool) -> Option<String> {
    (!exists(path)).then(|| path.to_string())
}

fn bat_dword(out: &mut String, key: &str, name: &str, v: Option<u32>) {
    match v {
        Some(v) => writeln_crlf(
            out,
            &format!("reg add \"{key}\" /v {name} /t REG_DWORD /d {v} /f"),
        ),
        None => bat_delete_value(out, key, name),
    }
}

fn bat_mask(out: &mut String, key: &str, name: &str, v: Option<u64>) {
    match v {
        Some(m) => {
            let hex: String = mask_bytes(m).iter().map(|b| format!("{b:02x}")).collect();
            writeln_crlf(
                out,
                &format!("reg add \"{key}\" /v {name} /t REG_BINARY /d {hex} /f"),
            );
        }
        None => bat_delete_value(out, key, name),
    }
}

/// Text inside a quoted batch argument: `cmd` still expands `%name%` there, so a
/// path such as `C:\Games\100%\a.exe` must have each `%` doubled to survive.
fn bat_literal(s: &str) -> String {
    s.replace('%', "%%")
}

fn writeln_crlf(out: &mut String, line: &str) {
    let _ = write!(out, "{line}\r\n");
}

#[derive(Debug, Clone, Default)]
pub struct IrqExport {
    pub path: String,
    pub device_priority: Option<u32>,
    pub device_policy: Option<u32>,
    pub assignment_set_override: Option<u64>,
    pub msi_supported: Option<u32>,
    pub message_number_limit: Option<u32>,
    /// The affinity / MSI key if it was missing at export time (see
    /// [`missing_key`]); `None` when the key exists.
    pub affinity_missing: Option<String>,
    pub msi_missing: Option<String>,
}

/// What restoring one device's export does: delete keys that didn't exist at export
/// time (first, since one can be a parent of the other), then write each remaining
/// key's values.
struct IrqRestore<'a> {
    deletes: Vec<&'a str>,
    write_affinity: bool,
    write_msi: bool,
}

impl IrqExport {
    fn restore(&self) -> IrqRestore<'_> {
        // A missing key is deleted only when none of its values is set.
        let affinity_set = self.device_priority.is_some()
            || self.device_policy.is_some()
            || self.assignment_set_override.is_some();
        let msi_set = self.msi_supported.is_some() || self.message_number_limit.is_some();
        let aff = self.affinity_missing.as_deref().filter(|_| !affinity_set);
        let msi = self.msi_missing.as_deref().filter(|_| !msi_set);
        let mut deletes = Vec::new();
        for k in [aff, msi].into_iter().flatten() {
            if !deletes.contains(&k) {
                deletes.push(k);
            }
        }
        IrqRestore {
            deletes,
            write_affinity: aff.is_none(),
            write_msi: msi.is_none(),
        }
    }
}

pub fn irq(devices: &[IrqExport], f: Format) -> String {
    let mut out = String::new();
    match f {
        Format::Reg => {
            out.push_str(REG_HEADER);
            for d in devices {
                let plan = d.restore();
                for k in &plan.deletes {
                    writeln_crlf(&mut out, &format!("[-HKEY_LOCAL_MACHINE\\{k}]"));
                    out.push_str("\r\n");
                }
                if plan.write_affinity {
                    writeln_crlf(
                        &mut out,
                        &format!("[HKEY_LOCAL_MACHINE\\{}{AFFINITY_SUBPATH}]", d.path),
                    );
                    reg_dword(&mut out, "DevicePriority", d.device_priority);
                    reg_dword(&mut out, "DevicePolicy", d.device_policy);
                    reg_mask(&mut out, "AssignmentSetOverride", d.assignment_set_override);
                    out.push_str("\r\n");
                }
                if plan.write_msi {
                    writeln_crlf(
                        &mut out,
                        &format!("[HKEY_LOCAL_MACHINE\\{}{MSI_SUBPATH}]", d.path),
                    );
                    reg_dword(&mut out, "MSISupported", d.msi_supported);
                    reg_dword(&mut out, "MessageNumberLimit", d.message_number_limit);
                    out.push_str("\r\n");
                }
            }
        }
        Format::Bat => {
            out.push_str(BAT_HEADER);
            for d in devices {
                let plan = d.restore();
                for k in &plan.deletes {
                    bat_delete_key(&mut out, &format!("HKLM\\{k}"));
                }
                if plan.write_affinity {
                    let aff = format!("HKLM\\{}{AFFINITY_SUBPATH}", d.path);
                    bat_dword(&mut out, &aff, "DevicePriority", d.device_priority);
                    bat_dword(&mut out, &aff, "DevicePolicy", d.device_policy);
                    bat_mask(
                        &mut out,
                        &aff,
                        "AssignmentSetOverride",
                        d.assignment_set_override,
                    );
                }
                if plan.write_msi {
                    let msi = format!("HKLM\\{}{MSI_SUBPATH}", d.path);
                    bat_dword(&mut out, &msi, "MSISupported", d.msi_supported);
                    bat_dword(&mut out, &msi, "MessageNumberLimit", d.message_number_limit);
                }
                out.push_str("\r\n");
            }
            out.push_str(BAT_FOOTER);
        }
    }
    out
}

#[derive(Debug, Clone, Default)]
pub struct IfeoExport {
    pub image: String,
    pub cpu_priority: Option<u32>,
    pub io_priority: Option<u32>,
    pub page_priority: Option<u32>,
}

pub fn ifeo(entries: &[IfeoExport], f: Format) -> String {
    let mut out = String::new();
    if f == Format::Reg {
        out.push_str(REG_HEADER);
    } else {
        out.push_str(BAT_HEADER);
    }
    let mut skipped = 0;
    for e in entries {
        // Key names come from the registry; see `exportable`.
        if !exportable(&e.image) {
            skipped += 1;
            continue;
        }
        let key = format!("HKEY_LOCAL_MACHINE\\{IFEO_PATH}\\{}\\PerfOptions", e.image);
        let values = [
            ("CpuPriorityClass", e.cpu_priority),
            ("IoPriority", e.io_priority),
            ("PagePriority", e.page_priority),
        ];
        match f {
            Format::Reg => {
                writeln_crlf(&mut out, &format!("[{key}]"));
                for (n, v) in values {
                    reg_dword(&mut out, n, v);
                }
            }
            Format::Bat => {
                for (n, v) in values {
                    bat_dword(&mut out, &bat_literal(&key), n, v);
                }
            }
        }
        out.push_str("\r\n");
    }
    note_skipped(&mut out, f, skipped);
    if f == Format::Bat {
        out.push_str(BAT_FOOTER);
    }
    out
}

/// `kgroup_missing`: `KGroups\00` if that key was missing at export time.
pub fn scheduling(
    reserved_cpu_sets: Option<u64>,
    small_processor_mask: Option<u64>,
    kgroup_missing: Option<&str>,
    f: Format,
) -> String {
    let kernel = format!("HKEY_LOCAL_MACHINE\\{KERNEL_PATH}");
    let kgroup = format!("{kernel}\\KGroups\\00");
    // Restoring "not set" when the key didn't exist deletes the key instead of
    // creating it empty.
    let kgroup_delete = kgroup_missing
        .filter(|_| small_processor_mask.is_none())
        .map(|k| format!("HKEY_LOCAL_MACHINE\\{k}"));
    let mut out = String::new();
    match f {
        Format::Reg => {
            out.push_str(REG_HEADER);
            writeln_crlf(&mut out, &format!("[{kernel}]"));
            reg_mask(&mut out, "ReservedCpuSets", reserved_cpu_sets);
            out.push_str("\r\n");
            match &kgroup_delete {
                Some(k) => writeln_crlf(&mut out, &format!("[-{k}]")),
                None => {
                    writeln_crlf(&mut out, &format!("[{kgroup}]"));
                    reg_mask(&mut out, "SmallProcessorMask", small_processor_mask);
                }
            }
        }
        Format::Bat => {
            out.push_str(BAT_HEADER);
            bat_mask(&mut out, &kernel, "ReservedCpuSets", reserved_cpu_sets);
            match &kgroup_delete {
                Some(k) => bat_delete_key(&mut out, k),
                None => bat_mask(
                    &mut out,
                    &kgroup,
                    "SmallProcessorMask",
                    small_processor_mask,
                ),
            }
            out.push_str(BAT_FOOTER);
        }
    }
    out
}

/// Whether registry-derived text can go into an export safely. A `"` would close
/// the quoted argument of a `.bat` command (batch has no escape for it there),
/// so the rest of the name would run as commands with the rights of whoever
/// runs the restore; a line break would start a new line of the `.bat` or
/// `.reg`. No real file path contains these, so entries that do are left out.
/// That matters because `HKCU\...\AppCompatFlags\Layers` is writable by any
/// program the user runs, while the restore is typically run as administrator.
fn exportable(s: &str) -> bool {
    !s.contains(['"', '\r', '\n', '\0'])
}

/// A fixed note for entries [`exportable`] left out; it never repeats their text.
fn note_skipped(out: &mut String, f: Format, skipped: usize) {
    if skipped == 0 {
        return;
    }
    let text =
        format!("{skipped} entry(s) left out: their names or values contain quotes or line breaks");
    match f {
        Format::Reg => writeln_crlf(out, &format!("; {text}")),
        Format::Bat => writeln_crlf(out, &format!("rem {text}")),
    }
    out.push_str("\r\n");
}

/// `.reg` string data: `\` and `"` escaped (only [`exportable`] text gets here).
fn reg_sz(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// `(hive key name, [(program path, layer value)])`
pub fn compat(hives: &[(&str, Vec<(String, String)>)], f: Format) -> String {
    let mut out = String::new();
    out.push_str(if f == Format::Reg {
        REG_HEADER
    } else {
        BAT_HEADER
    });
    let mut skipped = 0;
    for (hive, entries) in hives {
        let entries: Vec<_> = entries
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .filter(|(n, v)| {
                let ok = exportable(n) && exportable(v);
                skipped += usize::from(!ok);
                ok
            })
            .collect();
        if entries.is_empty() {
            continue;
        }
        let key = format!("{hive}\\{}", super::compat::COMPAT_PATH);
        if f == Format::Reg {
            writeln_crlf(&mut out, &format!("[{key}]"));
        }
        for (name, value) in entries {
            match f {
                Format::Reg => {
                    writeln_crlf(
                        &mut out,
                        &format!("\"{}\"=\"{}\"", reg_sz(name), reg_sz(value)),
                    );
                }
                Format::Bat => writeln_crlf(
                    &mut out,
                    &format!(
                        "reg add \"{key}\" /v \"{}\" /t REG_SZ /d \"{}\" /f",
                        bat_literal(name),
                        bat_literal(value)
                    ),
                ),
            }
        }
        out.push_str("\r\n");
    }
    note_skipped(&mut out, f, skipped);
    if f == Format::Bat {
        out.push_str(BAT_FOOTER);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_round_trip() {
        for m in [0u64, 1, 0b1010, u64::MAX, 1 << 63] {
            assert_eq!(mask_from_bytes(&mask_bytes(m)), m);
        }
        assert_eq!(mask_from_bytes(&[0x0f]), 0x0f);
    }

    #[test]
    fn irq_reg_format() {
        let s = irq(
            &[IrqExport {
                path: r"SYSTEM\CurrentControlSet\Enum\PCI\VEN_1&DEV_2\3".into(),
                device_priority: Some(3),
                assignment_set_override: Some(0b100),
                msi_supported: Some(1),
                ..Default::default()
            }],
            Format::Reg,
        );
        assert!(s.starts_with("Windows Registry Editor Version 5.00"));
        assert!(s.contains("\"DevicePriority\"=dword:00000003"));
        assert!(s.contains("\"DevicePolicy\"=-"));
        assert!(s.contains("\"AssignmentSetOverride\"=hex:04,00,00,00,00,00,00,00"));
    }

    #[test]
    fn irq_bat_format() {
        let s = irq(
            &[IrqExport {
                path: "P".into(),
                message_number_limit: Some(4),
                ..Default::default()
            }],
            Format::Bat,
        );
        let aff = r"HKLM\P\Device Parameters\Interrupt Management\Affinity Policy";
        // Absent values are deleted only if present, so a restore prints no errors.
        assert!(s.contains(&format!(
            r#"reg query "{aff}" /v DevicePriority >nul 2>&1 && reg delete "{aff}" /v DevicePriority /f"#
        )));
        assert!(s.contains("/v MessageNumberLimit /t REG_DWORD /d 4 /f"));
    }

    #[test]
    fn missing_key_is_only_the_key_itself() {
        let existing = [r"A", r"A\B"];
        let exists = |p: &str| existing.contains(&p);
        assert_eq!(missing_key(r"A\B", exists), None);
        // A missing parent is never returned: other keys may appear under it later.
        assert_eq!(missing_key(r"A\B\C\D", exists), Some(r"A\B\C\D".into()));
    }

    #[test]
    fn irq_restore_deletes_keys_that_did_not_exist() {
        let im = r"P\Device Parameters\Interrupt Management";
        let aff = format!(r"{im}\Affinity Policy");
        let msi = format!(r"{im}\MessageSignaledInterruptProperties");
        // Neither key existed: both are deleted, their shared parent is left alone,
        // and no empty keys are created.
        let d = IrqExport {
            path: "P".into(),
            affinity_missing: Some(aff.clone()),
            msi_missing: Some(msi.clone()),
            ..Default::default()
        };
        let s = irq(std::slice::from_ref(&d), Format::Reg);
        assert!(s.contains(&format!("[-HKEY_LOCAL_MACHINE\\{aff}]")));
        assert!(s.contains(&format!("[-HKEY_LOCAL_MACHINE\\{msi}]")));
        assert!(!s.contains(&format!("[-HKEY_LOCAL_MACHINE\\{im}]")));
        assert!(!s.contains("[HKEY_LOCAL_MACHINE"));
        let b = irq(&[d], Format::Bat);
        assert!(b.starts_with(BAT_HEADER));
        assert!(b.ends_with(BAT_FOOTER));
        assert!(b.contains(&format!(
            r#"reg query "HKLM\{aff}" >nul 2>&1 && reg delete "HKLM\{aff}" /f"#
        )));
        assert!(!b.contains(&format!(r#"reg delete "HKLM\{im}" /f"#)));
        assert!(!b.contains("reg add"));

        // Affinity key exists, MSI key doesn't: values for one, key delete for the other.
        let d = IrqExport {
            path: "P".into(),
            msi_missing: Some(msi.clone()),
            ..Default::default()
        };
        let s = irq(&[d], Format::Reg);
        assert!(s.contains("Affinity Policy]\r\n\"DevicePriority\"=-"));
        assert!(s.contains(&format!("[-HKEY_LOCAL_MACHINE\\{msi}]")));

        // A set value wins over a missing key, and deletes come before writes.
        let d = IrqExport {
            path: "P".into(),
            device_priority: Some(3),
            affinity_missing: Some(aff.clone()),
            msi_missing: Some(msi.clone()),
            ..Default::default()
        };
        let s = irq(&[d], Format::Reg);
        assert!(!s.contains(&format!("[-HKEY_LOCAL_MACHINE\\{aff}]")));
        let del = s
            .find(&format!("[-HKEY_LOCAL_MACHINE\\{msi}]"))
            .expect("delete");
        let add = s.find("\"DevicePriority\"=dword:00000003").expect("write");
        assert!(del < add);
    }

    #[test]
    fn scheduling_bat_hex() {
        let s = scheduling(Some(0x3), None, None, Format::Bat);
        assert!(s.contains("/v ReservedCpuSets /t REG_BINARY /d 0300000000000000 /f"));
        assert!(s.contains(r#"KGroups\00" /v SmallProcessorMask /f"#));
    }

    #[test]
    fn scheduling_restore_deletes_missing_kgroups() {
        let kg = format!(r"{KERNEL_PATH}\KGroups");
        let s = scheduling(None, None, Some(&kg), Format::Reg);
        assert!(s.contains(&format!("[-HKEY_LOCAL_MACHINE\\{kg}]")));
        assert!(!s.contains("SmallProcessorMask"));
        // A set mask is written even if the key was missing.
        let s = scheduling(None, Some(2), Some(&kg), Format::Reg);
        assert!(s.contains("\"SmallProcessorMask\"=hex:02,00"));
    }

    #[test]
    fn reg_is_utf16_with_bom() {
        let b = Format::Reg.encode("A");
        assert_eq!(b, vec![0xFF, 0xFE, b'A', 0]);
    }

    #[test]
    fn compat_escapes_paths() {
        let s = compat(
            &[(
                "HKEY_CURRENT_USER",
                vec![(r#"C:\Games\a.exe"#.into(), "~ RUNASADMIN".into())],
            )],
            Format::Reg,
        );
        assert!(s.contains(r#""C:\\Games\\a.exe"="~ RUNASADMIN""#));
    }

    #[test]
    fn hostile_registry_names_are_left_out_of_exports() {
        // Any program the user runs can write HKCU Layers; the export is run as
        // administrator. A quote must not let a name escape its argument.
        let evil = r#"C:\Games\" & calc & ".exe"#;
        let hives = [(
            "HKEY_CURRENT_USER",
            vec![
                (evil.to_string(), "~ RUNASADMIN".to_string()),
                (
                    r"C:\ok.exe".to_string(),
                    "~ RUNASADMIN\r\n[HKEY_X]".to_string(),
                ),
                (r"C:\Games\a.exe".to_string(), "~ RUNASADMIN".to_string()),
            ],
        )];
        for f in [Format::Bat, Format::Reg] {
            let s = compat(&hives, f);
            assert!(!s.contains("calc"), "{f:?}");
            assert!(!s.contains("HKEY_X"), "{f:?}");
            assert!(!s.contains("ok.exe"), "{f:?}");
            assert!(s.contains("2 entry(s) left out"), "{f:?}");
            assert!(s.contains(r"a.exe"), "{f:?}");
        }
        let s = ifeo(
            &[IfeoExport {
                image: "x\" & calc & \".exe".into(),
                ..Default::default()
            }],
            Format::Bat,
        );
        assert!(!s.contains("calc"));
        assert!(s.contains("rem 1 entry(s) left out"));
    }

    #[test]
    fn compat_bat_keeps_percent_signs() {
        let s = compat(
            &[(
                "HKEY_CURRENT_USER",
                vec![(
                    r"C:\Games\100%\%USERNAME%.exe".into(),
                    "~ RUNASADMIN".into(),
                )],
            )],
            Format::Bat,
        );
        assert!(s.contains(r#"/v "C:\Games\100%%\%%USERNAME%%.exe" /t REG_SZ"#));
    }
}
