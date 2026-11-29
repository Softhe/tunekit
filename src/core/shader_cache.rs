//! AMD `UMD\ShaderCache` encoding. Older drivers store REG_BINARY `[ascii digit, 0]`,
//! newer Radeon Software rewrites it as REG_SZ with a different digit mapping.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShaderCache {
    On,
    AmdOptimized,
    Off,
}

impl ShaderCache {
    pub const ALL: [ShaderCache; 3] =
        [ShaderCache::AmdOptimized, ShaderCache::On, ShaderCache::Off];

    pub fn label(self) -> &'static str {
        match self {
            ShaderCache::On => "Always on",
            ShaderCache::AmdOptimized => "AMD optimized",
            ShaderCache::Off => "Off",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stored {
    Missing,
    Binary(Vec<u8>),
    String(String),
    Other { reg_type: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decoded {
    Mode(ShaderCache),
    /// No value: the driver default (AMD optimized) applies.
    Default,
    Unknown(String),
}

pub fn decode(v: &Stored) -> Decoded {
    match v {
        Stored::Missing => Decoded::Default,
        Stored::Binary(b) if b.is_empty() => Decoded::Default,
        Stored::Binary(b) => match (b.first(), b.get(1)) {
            (Some(0x32), Some(0)) => Decoded::Mode(ShaderCache::On),
            (Some(0x31), Some(0)) => Decoded::Mode(ShaderCache::AmdOptimized),
            (Some(0x30), Some(0)) => Decoded::Mode(ShaderCache::Off),
            _ => Decoded::Unknown(format!(
                "binary {}",
                b.iter()
                    .map(|x| format!("{x:02X}"))
                    .collect::<Vec<_>>()
                    .join("-")
            )),
        },
        Stored::String(s) => match s.trim() {
            "2" => Decoded::Mode(ShaderCache::On),
            "1" => Decoded::Mode(ShaderCache::AmdOptimized),
            "0" => Decoded::Mode(ShaderCache::Off),
            other => Decoded::Unknown(format!("string \"{other}\"")),
        },
        Stored::Other { reg_type } => Decoded::Unknown(format!("registry type {reg_type}")),
    }
}

/// Encode `mode`, preserving the string format if that's what the driver uses.
pub fn encode(mode: ShaderCache, existing: &Stored) -> Stored {
    if matches!(existing, Stored::String(_)) {
        let s = match mode {
            ShaderCache::On => "2",
            ShaderCache::AmdOptimized => "1",
            ShaderCache::Off => "0",
        };
        Stored::String(s.into())
    } else {
        let b = match mode {
            ShaderCache::On => 0x32,
            ShaderCache::AmdOptimized => 0x31,
            ShaderCache::Off => 0x30,
        };
        Stored::Binary(vec![b, 0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_both_formats() {
        for m in ShaderCache::ALL {
            let b = encode(m, &Stored::Missing);
            assert_eq!(decode(&b), Decoded::Mode(m));
            let s = encode(m, &Stored::String("1".into()));
            assert!(matches!(s, Stored::String(_)));
            assert_eq!(decode(&s), Decoded::Mode(m));
        }
    }

    #[test]
    fn legacy_mapping() {
        assert_eq!(
            decode(&Stored::Binary(vec![0x32, 0])),
            Decoded::Mode(ShaderCache::On)
        );
        assert_eq!(
            decode(&Stored::String("0".into())),
            Decoded::Mode(ShaderCache::Off)
        );
        assert_eq!(decode(&Stored::Missing), Decoded::Default);
        assert!(matches!(
            decode(&Stored::Binary(vec![9, 9])),
            Decoded::Unknown(_)
        ));
    }
}
