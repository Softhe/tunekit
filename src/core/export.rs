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

use super::tweaks::Root;
use std::io;

pub const PRIORITIES: [&str; 3] = ["CpuPriorityClass", "IoPriority", "PagePriority"];

pub fn mask_from_bytes(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() || bytes.len() > 8 {
        return None;
    }
    let mut buffer = [0; 8];
    buffer[..bytes.len()].copy_from_slice(bytes);
    Some(u64::from_le_bytes(buffer))
}

pub struct Snapshot {
    format: Format,
    text: String,
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(s, "{b:02x}").unwrap();
    }
    s
}
fn wide_hex(s: &str) -> String {
    hex(&s
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>())
}

impl Snapshot {
    pub fn new(format: Format) -> Self {
        let text = match format {
            Format::Reg => REG_HEADER.to_owned(),
            Format::Bat => include_str!("restore.bat")
                .lines()
                .map(|l| format!("{l}\r\n"))
                .collect(),
        };
        Self { format, text }
    }
    pub fn finish(self) -> String {
        self.text
    }

    // None is reserved for a confirmed absent value. Preserve the registry
    // type number and bytes separately from the UI's decoded representation.
    pub fn push(
        &mut self,
        root: Root,
        path: &str,
        name: &str,
        raw: Option<(u32, &[u8])>,
    ) -> io::Result<()> {
        let invalid = || {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(r"Cannot safely export {path}\{name}"),
            )
        };
        if path.contains(['\0', '\r', '\n', '"', ']']) || name.contains(['\0', '\r', '\n', '"']) {
            return Err(invalid());
        }
        let (kind, data) = match raw {
            None => ("Delete", &[][..]),
            Some((4, b)) if b.len() == 4 => ("DWord", b),
            Some((11, b)) if b.len() == 8 => ("QWord", b),
            Some((3, b)) => ("Binary", b),
            Some((t @ (1 | 2), b)) if b.len().is_multiple_of(2) && b.ends_with(&[0, 0]) => {
                let words = b
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .copied()
                    .map(u16::from_le_bytes)
                    .collect::<Vec<_>>();
                let value = String::from_utf16(&words[..words.len() - 1]).map_err(|_| invalid())?;
                if value.contains('\0') {
                    return Err(invalid());
                }
                (if t == 1 { "String" } else { "ExpandString" }, b)
            }
            _ => return Err(invalid()),
        };
        match self.format {
            Format::Reg => {
                let out = &mut self.text;
                write!(
                    out,
                    "[{}\\{path}]\r\n\"{}\"=",
                    root.reg_name(),
                    name.replace('\\', "\\\\")
                )
                .unwrap();
                if let Some((ty, _)) = raw {
                    write!(out, "hex({ty:x}):").unwrap();
                    for (i, b) in data.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                            if i % 24 == 0 {
                                out.push_str("\\\r\n  ");
                            }
                        }
                        write!(out, "{b:02x}").unwrap();
                    }
                } else {
                    out.push('-')
                }
                out.push_str("\r\n\r\n");
            }
            Format::Bat => {
                // Only hex data follows the fixed script, never executable input.
                let hive = match root {
                    Root::CurrentUser => "CurrentUser",
                    Root::LocalMachine => "LocalMachine",
                };
                write!(
                    self.text,
                    "{hive}|{}|{}|{kind}|{}\r\n",
                    wide_hex(path),
                    wide_hex(name),
                    hex(data)
                )
                .unwrap();
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Root::LocalMachine as LM;
    #[test]
    fn masks() {
        for n in [0, 1, 1 << 63, u64::MAX] {
            assert_eq!(mask_from_bytes(&mask_bytes(n)), Some(n))
        }
        assert_eq!(mask_from_bytes(&[15]), Some(15));
        assert_eq!(mask_from_bytes(&[]), None);
        assert_eq!(mask_from_bytes(&[1; 9]), None);
    }
    #[test]
    fn reg_encoding() {
        assert_eq!(Format::Reg.encode("A"), [255, 254, 65, 0]);
    }
    #[test]
    fn value_only_restore() {
        for f in [Format::Reg, Format::Bat] {
            let mut s = Snapshot::new(f);
            for name in ["DevicePriority", "MSISupported", "SmallProcessorMask"] {
                s.push(LM, "Test", name, None).unwrap();
            }
            let text = s.finish();
            assert!(!text.contains("[-") && !text.contains("DeleteSubKey"));
            assert_eq!(
                text.matches(if f == Format::Reg { "\"=-" } else { "|Delete|" })
                    .count(),
                3
            );
        }
    }
    #[test]
    fn preserves_types_and_lengths() {
        let mut s = Snapshot::new(Format::Reg);
        for (t, b) in [
            (1, &[50, 0, 0, 0][..]),
            (11, &[1; 8]),
            (3, &[1, 2]),
            (4, &[255; 4]),
            (3, &[3; 16]),
        ] {
            s.push(LM, "Test", "Value", Some((t, b))).unwrap();
        }
        let text = s.finish();
        for token in [
            "hex(1):32,00,00,00",
            "hex(b):01",
            "hex(3):01,02\r\n",
            "hex(4):ff,ff,ff,ff",
            &"03,".repeat(15),
        ] {
            assert!(text.contains(token))
        }
    }
    #[test]
    fn rejects_invalid_data() {
        for f in [Format::Reg, Format::Bat] {
            let mut s = Snapshot::new(f);
            for bad in ["a\"b", "a\r\nb", "a\0b"] {
                assert!(s.push(LM, bad, "v", None).is_err());
                assert!(s.push(LM, "p", bad, None).is_err());
            }
            for data in [(4, &[0][..]), (1, &[2, 0]), (99, &[])] {
                assert!(s.push(LM, "p", "v", Some(data)).is_err())
            }
        }
    }
    #[test]
    fn batch_encodes_user_data() {
        let mut s = Snapshot::new(Format::Bat);
        let path = r"C:\Games\100%\%USERNAME% & !José!.exe";
        s.push(Root::CurrentUser, "Layers", path, Some((1, &[38, 0, 0, 0])))
            .unwrap();
        let text = s.finish();
        assert!(!text.contains(path));
        assert!(text.contains(&wide_hex(path)));
        assert!(text.contains("if ($failed) { exit 1 }"));
    }
    #[test]
    fn escaped_compat_name() {
        let mut s = Snapshot::new(Format::Reg);
        s.push(
            Root::CurrentUser,
            "Layers",
            r"C:\Games\a.exe",
            Some((1, &[0, 0])),
        )
        .unwrap();
        assert!(s.finish().contains(r"C:\\Games\\a.exe"));
    }

    #[test]
    fn multi_line_binary_keeps_every_byte() {
        let mut s = Snapshot::new(Format::Reg);
        s.push(LM, "Test", "Value", Some((3, &[0xab; 80]))).unwrap();
        let text = s.finish();
        assert_eq!(text.matches("ab").count(), 80);
        assert_eq!(text.matches(",\\\r\n  ").count(), 3);
    }

    #[test]
    fn batch_preserves_short_binary_and_expanded_strings() {
        let mut s = Snapshot::new(Format::Bat);
        s.push(LM, "Test", "Value", Some((3, &[0, 255]))).unwrap();
        s.push(LM, "Test", "Value", Some((2, &[65, 0, 0, 0])))
            .unwrap();
        let text = s.finish();
        assert!(text.contains("|Binary|00ff\r\n"));
        assert!(text.contains("|ExpandString|41000000\r\n"));
    }

    #[test]
    fn invalid_string_does_not_generate_delete() {
        let mut s = Snapshot::new(Format::Reg);
        let invalid = [0, 0, 65, 0, 0, 0];
        assert!(s.push(LM, "Test", "Value", Some((1, &invalid))).is_err());
        assert_eq!(s.finish(), REG_HEADER);
    }
}
