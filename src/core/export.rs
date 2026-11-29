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

fn bat_dword(out: &mut String, key: &str, name: &str, v: Option<u32>) {
    match v {
        Some(v) => writeln_crlf(
            out,
            &format!("reg add \"{key}\" /v {name} /t REG_DWORD /d {v} /f"),
        ),
        None => writeln_crlf(out, &format!("reg delete \"{key}\" /v {name} /f")),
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
        None => writeln_crlf(out, &format!("reg delete \"{key}\" /v {name} /f")),
    }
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
}

pub fn irq(devices: &[IrqExport], f: Format) -> String {
    let mut out = String::new();
    match f {
        Format::Reg => {
            out.push_str(REG_HEADER);
            for d in devices {
                writeln_crlf(
                    &mut out,
                    &format!("[HKEY_LOCAL_MACHINE\\{}{AFFINITY_SUBPATH}]", d.path),
                );
                reg_dword(&mut out, "DevicePriority", d.device_priority);
                reg_dword(&mut out, "DevicePolicy", d.device_policy);
                reg_mask(&mut out, "AssignmentSetOverride", d.assignment_set_override);
                out.push_str("\r\n");
                writeln_crlf(
                    &mut out,
                    &format!("[HKEY_LOCAL_MACHINE\\{}{MSI_SUBPATH}]", d.path),
                );
                reg_dword(&mut out, "MSISupported", d.msi_supported);
                reg_dword(&mut out, "MessageNumberLimit", d.message_number_limit);
                out.push_str("\r\n");
            }
        }
        Format::Bat => {
            out.push_str("@echo off\r\nsetlocal\r\n\r\n");
            for d in devices {
                let aff = format!("HKLM\\{}{AFFINITY_SUBPATH}", d.path);
                let msi = format!("HKLM\\{}{MSI_SUBPATH}", d.path);
                bat_dword(&mut out, &aff, "DevicePriority", d.device_priority);
                bat_dword(&mut out, &aff, "DevicePolicy", d.device_policy);
                bat_mask(
                    &mut out,
                    &aff,
                    "AssignmentSetOverride",
                    d.assignment_set_override,
                );
                bat_dword(&mut out, &msi, "MSISupported", d.msi_supported);
                bat_dword(&mut out, &msi, "MessageNumberLimit", d.message_number_limit);
                out.push_str("\r\n");
            }
            out.push_str("endlocal\r\n");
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
        out.push_str("@echo off\r\nsetlocal\r\n\r\n");
    }
    for e in entries {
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
                    bat_dword(&mut out, &key, n, v);
                }
            }
        }
        out.push_str("\r\n");
    }
    if f == Format::Bat {
        out.push_str("endlocal\r\n");
    }
    out
}

pub fn scheduling(
    reserved_cpu_sets: Option<u64>,
    small_processor_mask: Option<u64>,
    f: Format,
) -> String {
    let kernel = format!("HKEY_LOCAL_MACHINE\\{KERNEL_PATH}");
    let kgroup = format!("{kernel}\\KGroups\\00");
    let mut out = String::new();
    match f {
        Format::Reg => {
            out.push_str(REG_HEADER);
            writeln_crlf(&mut out, &format!("[{kernel}]"));
            reg_mask(&mut out, "ReservedCpuSets", reserved_cpu_sets);
            out.push_str("\r\n");
            writeln_crlf(&mut out, &format!("[{kgroup}]"));
            reg_mask(&mut out, "SmallProcessorMask", small_processor_mask);
        }
        Format::Bat => {
            out.push_str("@echo off\r\n");
            bat_mask(&mut out, &kernel, "ReservedCpuSets", reserved_cpu_sets);
            bat_mask(
                &mut out,
                &kgroup,
                "SmallProcessorMask",
                small_processor_mask,
            );
        }
    }
    out
}

/// `(hive key name, [(program path, layer value)])`
pub fn compat(hives: &[(&str, Vec<(String, String)>)], f: Format) -> String {
    let mut out = String::new();
    out.push_str(if f == Format::Reg {
        REG_HEADER
    } else {
        "@echo off\r\nsetlocal\r\n\r\n"
    });
    for (hive, entries) in hives {
        let entries: Vec<_> = entries.iter().filter(|(_, v)| !v.is_empty()).collect();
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
                    let esc = name.replace('\\', "\\\\").replace('"', "\\\"");
                    writeln_crlf(&mut out, &format!("\"{esc}\"=\"{value}\""));
                }
                Format::Bat => writeln_crlf(
                    &mut out,
                    &format!("reg add \"{key}\" /v \"{name}\" /t REG_SZ /d \"{value}\" /f"),
                ),
            }
        }
        out.push_str("\r\n");
    }
    if f == Format::Bat {
        out.push_str("endlocal\r\n");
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
        assert!(s.contains(r#"reg delete "HKLM\P\Device Parameters\Interrupt Management\Affinity Policy" /v DevicePriority /f"#));
        assert!(s.contains("/v MessageNumberLimit /t REG_DWORD /d 4 /f"));
    }

    #[test]
    fn scheduling_bat_hex() {
        let s = scheduling(Some(0x3), None, Format::Bat);
        assert!(s.contains("/v ReservedCpuSets /t REG_BINARY /d 0300000000000000 /f"));
        assert!(s.contains(r#"KGroups\00" /v SmallProcessorMask /f"#));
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
}
