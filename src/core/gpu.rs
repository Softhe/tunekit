//! GPU classification: vendor, integrated vs discrete, virtual adapters, and
//! primary-adapter selection. Platform independent so it can be unit tested.

use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Vendor {
    Amd,
    Nvidia,
    Intel,
    Microsoft,
    Virtual,
    Unknown,
}

impl Vendor {
    pub fn label(self) -> &'static str {
        match self {
            Vendor::Amd => "AMD",
            Vendor::Nvidia => "NVIDIA",
            Vendor::Intel => "Intel",
            Vendor::Microsoft => "Microsoft",
            Vendor::Virtual => "Virtual",
            Vendor::Unknown => "Unknown",
        }
    }

    /// Where to get the latest driver. For NVIDIA this is NVCleanstall, which
    /// installs the driver without the extra components.
    pub fn driver_url(self) -> Option<&'static str> {
        match self {
            Vendor::Amd => Some("https://www.amd.com/en/support"),
            Vendor::Nvidia => Some("https://www.techpowerup.com/nvcleanstall/"),
            Vendor::Intel => {
                Some("https://www.intel.com/content/www/us/en/download-center/home.html")
            }
            _ => None,
        }
    }
}

/// Raw facts about one display adapter, as gathered from the OS.
#[derive(Debug, Clone, Default)]
pub struct AdapterFacts {
    pub name: String,
    pub driver_version: String,
    /// Device instance id, e.g. `PCI\VEN_1002&DEV_744C&...`.
    pub instance_id: String,
    /// Comma/semicolon separated user-mode driver files (InstalledDisplayDrivers).
    pub driver_files: String,
    /// PnP problem code; 0 means the device is working.
    pub problem_code: u32,
    pub memory_bytes: u64,
    /// Class driver key, e.g. `{4d36e968-e325-11ce-bfc1-08002be10318}\0001`.
    pub driver_key: String,
}

#[derive(Debug, Clone)]
pub struct Adapter {
    pub facts: AdapterFacts,
    pub vendor_id: Option<u16>,
    pub device_id: Option<u16>,
    pub vendor: Vendor,
    pub integrated: bool,
    pub is_virtual: bool,
    pub is_pci: bool,
    pub enabled: bool,
    pub score: i32,
}

impl Adapter {
    /// Real, enabled hardware worth targeting for fixes.
    pub fn usable(&self) -> bool {
        self.enabled
            && self.is_pci
            && !self.is_virtual
            && !matches!(
                self.vendor,
                Vendor::Microsoft | Vendor::Virtual | Vendor::Unknown
            )
    }

    pub fn kind_label(&self) -> &'static str {
        if self.is_virtual {
            "Virtual"
        } else if self.integrated {
            "Integrated"
        } else {
            "Discrete"
        }
    }

    /// The driver version as the vendor's own tools show it: NVIDIA's release
    /// number (`591.74`) for NVIDIA, otherwise the Windows version unchanged.
    pub fn driver_version_label(&self) -> String {
        let windows = &self.facts.driver_version;
        match self.vendor {
            Vendor::Nvidia => nvidia_release(windows).unwrap_or_else(|| windows.clone()),
            _ => windows.clone(),
        }
    }

    /// The four-digit class profile (e.g. `0001`) this adapter's driver uses.
    pub fn class_profile(&self) -> Option<&str> {
        let (_, idx) = self.facts.driver_key.rsplit_once('\\')?;
        (idx.len() == 4 && idx.bytes().all(|b| b.is_ascii_digit())).then_some(idx)
    }
}

static PCI_IDS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)VEN_([0-9A-F]{4}).*DEV_([0-9A-F]{4})").unwrap());

static DISCRETE_MARKER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)\b(",
        r"RX\s*\d|Radeon\s+RX|Radeon\s+Pro|Radeon\s+VII|",
        r"FirePro|FireGL|Instinct|Radeon\s+HD\s*\d{3,4}|",
        r"RTX|GTX|GT\s*\d{3,4}|GeForce|Quadro|Tesla|Titan|NVS|",
        r"Arc\s*(A|B)?\d{3,4}|Data\s*Center\s*GPU",
        r")\b"
    ))
    .unwrap()
});

static AMD_INTEGRATED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)(",
        r"Radeon\s*\(TM\)\s*Graphics|Radeon™\s*Graphics|",
        r"AMD\s+Radeon(\s*\(TM\))?(\s*™)?\s+Graphics|Radeon\s+Graphics|",
        r"RX\s*Vega\s*Graphics|Radeon\s+Vega\s+\d+\s+Graphics|",
        r"Radeon\s+\d{3,4}M\s+Graphics|Graphics\s*$",
        r")"
    ))
    .unwrap()
});

static AMD_RX_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bRX\s*\d{3,4}\b").unwrap());
static AMD_MOBILE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)Radeon\s+\d{3,4}M\b").unwrap());
static NV_SERIES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(GTX|RTX)\s*\d").unwrap());
static INTEL_ARC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bArc\s*(A|B)?\d{3,4}\b").unwrap());
static INTEL_ARC_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bArc\b").unwrap());
static INTEL_ARC_NUM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(A|B)?\d{3,4}\b").unwrap());

const VIRTUAL_HINTS: &[&str] = &[
    "microsoft basic display",
    "microsoft remote display",
    "microsoft hyper-v",
    "hyper-v video",
    "vmware",
    "virtualbox",
    "vbox",
    "parallels",
    "citrix",
    "remote desktop",
    "indirect display",
    "virtual gpu",
    "virtio",
    "qxl",
    "bochs",
    "google virtual",
    "virtual adapter",
];

fn contains_ci(haystack: &str, needles: &[&str]) -> bool {
    let h = haystack.to_lowercase();
    needles.iter().any(|n| h.contains(&n.to_lowercase()))
}

fn is_virtual_name(text: &str) -> bool {
    let lower = text.to_lowercase();
    VIRTUAL_HINTS.iter().any(|h| lower.contains(h))
}

pub fn parse_pci_ids(instance_id: &str) -> (Option<u16>, Option<u16>) {
    PCI_IDS
        .captures(instance_id)
        .map(|c| {
            (
                u16::from_str_radix(&c[1], 16).ok(),
                u16::from_str_radix(&c[2], 16).ok(),
            )
        })
        .unwrap_or((None, None))
}

pub fn resolve_vendor(vendor_id: Option<u16>, driver_files: &str, name: &str) -> Vendor {
    if let Some(ven) = vendor_id {
        match ven {
            0x1002 | 0x1022 => return Vendor::Amd,
            0x10de => return Vendor::Nvidia,
            0x8086 => return Vendor::Intel,
            0x1414 => return Vendor::Microsoft,
            0x15ad | 0x80ee | 0x1af4 | 0x1ab8 | 0x1234 | 0x5853 => return Vendor::Virtual,
            _ => {}
        }
    }

    let d = driver_files.to_lowercase();
    if !d.is_empty() {
        if ["ati", "amd"].iter().any(|n| d.contains(n)) {
            return Vendor::Amd;
        }
        if ["nvld", "nvd3d", "nvwgf", "nvgpu"]
            .iter()
            .any(|n| d.contains(n))
        {
            return Vendor::Nvidia;
        }
        if ["igdu", "iglk", "intel", "ixe"]
            .iter()
            .any(|n| d.contains(n))
        {
            return Vendor::Intel;
        }
        if ["basicdisplay", "framebuf"].iter().any(|n| d.contains(n)) {
            return Vendor::Microsoft;
        }
    }

    if is_virtual_name(name) {
        return Vendor::Virtual;
    }
    if contains_ci(name, &["AMD", "Radeon", "Advanced Micro Devices", "ATI "]) {
        return Vendor::Amd;
    }
    if contains_ci(name, &["NVIDIA", "GeForce", "Quadro", "Tesla", "Titan"])
        || NV_SERIES.is_match(name)
    {
        return Vendor::Nvidia;
    }
    if contains_ci(name, &["Intel", "Iris", "UHD Graphics", "HD Graphics"])
        || INTEL_ARC.is_match(name)
    {
        return Vendor::Intel;
    }
    if contains_ci(name, &["Microsoft Basic", "Microsoft Remote"]) {
        return Vendor::Microsoft;
    }
    Vendor::Unknown
}

pub fn detect_integrated(vendor: Vendor, name: &str) -> bool {
    if name.trim().is_empty() || DISCRETE_MARKER.is_match(name) {
        return false;
    }
    match vendor {
        // Intel discrete is Arc A/B-series; nearly everything else is an iGPU.
        Vendor::Intel => !(INTEL_ARC_WORD.is_match(name) && INTEL_ARC_NUM.is_match(name)),
        Vendor::Amd => {
            if AMD_INTEGRATED.is_match(name) {
                !AMD_RX_NUMBER.is_match(name)
            } else {
                AMD_MOBILE.is_match(name)
            }
        }
        _ => false,
    }
}

fn score(a: &Adapter) -> i32 {
    let mut s = 0;
    if !a.enabled {
        s -= 1000;
    }
    if a.is_virtual {
        s -= 800;
    }
    if a.vendor == Vendor::Microsoft {
        s -= 700;
    }
    if a.vendor == Vendor::Unknown {
        s -= 100;
    }
    if !a.is_pci {
        s -= 400;
    }
    if a.usable() {
        s += if a.integrated { 120 } else { 300 };
    }
    s += match a.vendor {
        Vendor::Amd if !a.integrated => 20,
        Vendor::Nvidia => 15,
        Vendor::Intel if !a.integrated => 10,
        _ => 0,
    };
    let mb = a.facts.memory_bytes / (1024 * 1024);
    s += (mb / 512).min(64) as i32;
    if a.facts.name.chars().count() > 12 {
        s += 5;
    }
    s
}

pub fn classify(facts: AdapterFacts) -> Adapter {
    let (vendor_id, device_id) = parse_pci_ids(&facts.instance_id);
    let vendor = resolve_vendor(vendor_id, &facts.driver_files, &facts.name);
    let is_virtual =
        matches!(vendor, Vendor::Virtual | Vendor::Microsoft) || is_virtual_name(&facts.name);
    let integrated = !is_virtual && detect_integrated(vendor, &facts.name);
    let is_pci = facts.instance_id.to_ascii_uppercase().starts_with("PCI\\");
    let enabled = facts.problem_code == 0;
    let mut a = Adapter {
        facts,
        vendor_id,
        device_id,
        vendor,
        integrated,
        is_virtual,
        is_pci,
        enabled,
        score: 0,
    };
    a.score = score(&a);
    a
}

/// Index of the adapter the UI should treat as primary.
pub fn select_primary(adapters: &[Adapter]) -> Option<usize> {
    let any_usable = adapters.iter().any(Adapter::usable);
    adapters
        .iter()
        .enumerate()
        .filter(|(_, a)| !any_usable || a.usable())
        .max_by(|(_, a), (_, b)| {
            a.score
                .cmp(&b.score)
                .then(b.integrated.cmp(&a.integrated))
                .then(a.facts.name.len().cmp(&b.facts.name.len()))
        })
        .map(|(i, _)| i)
}

/// Summary of the machine's GPUs used to gate vendor-specific features.
#[derive(Debug, Clone, Default)]
pub struct GpuSummary {
    pub adapters: Vec<Adapter>,
    pub primary: Option<usize>,
}

impl GpuSummary {
    pub fn new(facts: Vec<AdapterFacts>) -> Self {
        let adapters: Vec<_> = facts
            .into_iter()
            .filter(|f| !f.name.trim().is_empty())
            .map(classify)
            .collect();
        let primary = select_primary(&adapters);
        Self { adapters, primary }
    }

    pub fn primary(&self) -> Option<&Adapter> {
        self.primary.map(|i| &self.adapters[i])
    }

    /// AMD tooling applies if any real AMD GPU is present (covers hybrid laptops).
    pub fn has_amd(&self) -> bool {
        self.adapters
            .iter()
            .any(|a| a.vendor == Vendor::Amd && a.enabled && !a.is_virtual)
    }

    pub fn amd_adapters(&self) -> impl Iterator<Item = &Adapter> {
        self.adapters
            .iter()
            .filter(|a| a.vendor == Vendor::Amd && !a.is_virtual)
    }

    /// Vendor used for the "download drivers" button.
    pub fn download_vendor(&self) -> Option<Vendor> {
        let primary = self.primary().map(|a| a.vendor);
        if let Some(v) = primary.filter(|v| v.driver_url().is_some()) {
            return Some(v);
        }
        self.adapters
            .iter()
            .filter(|a| a.usable())
            .max_by_key(|a| a.score)
            .map(|a| a.vendor)
            .or(self.has_amd().then_some(Vendor::Amd))
            .filter(|v| v.driver_url().is_some())
    }

    /// RDNA4 GPUs (Radeon RX 9000 series, Radeon AI PRO R9700) must not have
    /// ULPS disabled.
    pub fn has_rdna4(&self) -> bool {
        self.amd_adapters()
            .any(|a| is_rdna4(a.device_id, &a.facts.name))
    }
}

/// PCI device ids of RDNA4 GPUs (pci.ids, 2026-11-30): Navi 48 is the RX 9070
/// family (`7550`) and the Radeon AI PRO R9700 (`7551`); Navi 44 is the RX 9050
/// and RX 9060 family (`7590`).
const RDNA4_DEVICE_IDS: [u16; 3] = [0x7550, 0x7551, 0x7590];

/// RDNA4 names, for ids not in the list above: `RX 9xxx` (desktop and mobile,
/// such as `RX 9070M`) and `R9xxx` (Radeon AI PRO R9700). The older
/// `Radeon R9 290` has a space after `R9` and doesn't match.
static RDNA4_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(RX\s*9\d{3}|R9\d{3})").unwrap());

/// Whether an AMD adapter is RDNA4: by PCI device id, or else by name.
pub fn is_rdna4(device_id: Option<u16>, name: &str) -> bool {
    device_id.is_some_and(|d| RDNA4_DEVICE_IDS.contains(&d)) || RDNA4_NAME.is_match(name)
}

/// NVIDIA's release number from a Windows driver version: the last five digits
/// of the third and fourth parts, with a dot before the final two
/// (`32.0.15.9174` → `591.74`, `31.0.15.3758` → `537.58`).
pub fn nvidia_release(windows_version: &str) -> Option<String> {
    let parts: Vec<&str> = windows_version.trim().split('.').collect();
    let [_, _, build, revision] = parts[..] else {
        return None;
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(build) || !digits(revision) || revision.len() > 4 {
        return None;
    }
    let joined = format!("{build}{revision:0>4}");
    let last5 = &joined[joined.len().checked_sub(5)?..];
    let (major, minor) = last5.split_at(3);
    Some(format!("{}.{minor}", major.trim_start_matches('0')))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(name: &str, id: &str) -> AdapterFacts {
        AdapterFacts {
            name: name.into(),
            instance_id: id.into(),
            ..Default::default()
        }
    }

    #[test]
    fn nvidia_release_numbers() {
        assert_eq!(nvidia_release("32.0.15.9174").as_deref(), Some("591.74"));
        assert_eq!(nvidia_release("31.0.15.3758").as_deref(), Some("537.58"));
        assert_eq!(nvidia_release("27.21.14.5671").as_deref(), Some("456.71"));
        assert_eq!(nvidia_release("32.0.15.6094").as_deref(), Some("560.94"));
        assert_eq!(nvidia_release("31.0.15.105").as_deref(), Some("501.05"));
        assert_eq!(nvidia_release("?"), None);
        assert_eq!(nvidia_release("32.0.15"), None);
        assert_eq!(nvidia_release("32.0.x.9174"), None);

        let mut a = classify(facts("RTX", r"PCI\VEN_10DE&DEV_2786"));
        a.facts.driver_version = "32.0.15.9174".into();
        assert_eq!(a.driver_version_label(), "591.74");
        let mut b = classify(facts("Radeon", r"PCI\VEN_1002&DEV_744C"));
        b.facts.driver_version = "32.0.21025.1024".into();
        assert_eq!(b.driver_version_label(), "32.0.21025.1024");
    }

    #[test]
    fn vendor_from_pci_id() {
        let a = classify(facts("Something", r"PCI\VEN_10DE&DEV_2684&SUBSYS_0"));
        assert_eq!(a.vendor, Vendor::Nvidia);
        assert_eq!(a.device_id, Some(0x2684));
        assert!(a.usable());
    }

    #[test]
    fn amd_apu_is_integrated_and_dgpu_wins() {
        let s = GpuSummary::new(vec![
            facts("AMD Radeon(TM) Graphics", r"PCI\VEN_1002&DEV_164E"),
            facts("AMD Radeon RX 7900 XTX", r"PCI\VEN_1002&DEV_744C"),
        ]);
        assert!(s.adapters[0].integrated);
        assert!(!s.adapters[1].integrated);
        assert_eq!(s.primary, Some(1));
        assert!(s.has_amd());
    }

    #[test]
    fn radeon_780m_is_integrated() {
        assert!(detect_integrated(Vendor::Amd, "AMD Radeon 780M"));
        assert!(!detect_integrated(Vendor::Amd, "AMD Radeon RX 6500 XT"));
    }

    #[test]
    fn intel_arc_discrete_vs_uhd() {
        assert!(!detect_integrated(
            Vendor::Intel,
            "Intel(R) Arc(TM) A770 Graphics"
        ));
        assert!(detect_integrated(
            Vendor::Intel,
            "Intel(R) UHD Graphics 770"
        ));
    }

    #[test]
    fn basic_display_is_virtual_and_not_primary_when_real_gpu_exists() {
        let s = GpuSummary::new(vec![
            facts("Microsoft Basic Display Adapter", r"ROOT\BasicDisplay\0000"),
            facts("NVIDIA GeForce RTX 4070", r"PCI\VEN_10DE&DEV_2786"),
        ]);
        assert!(s.adapters[0].is_virtual);
        assert_eq!(s.primary, Some(1));
        assert_eq!(s.download_vendor(), Some(Vendor::Nvidia));
    }

    #[test]
    fn only_virtual_adapter_still_selected() {
        let s = GpuSummary::new(vec![facts("VMware SVGA 3D", r"PCI\VEN_15AD&DEV_0405")]);
        assert_eq!(s.primary, Some(0));
        assert_eq!(s.download_vendor(), None);
    }

    #[test]
    fn hybrid_nvidia_primary_still_enables_amd_tools() {
        let s = GpuSummary::new(vec![
            facts("AMD Radeon(TM) Graphics", r"PCI\VEN_1002&DEV_1681"),
            facts(
                "NVIDIA GeForce RTX 3060 Laptop GPU",
                r"PCI\VEN_10DE&DEV_2560",
            ),
        ]);
        assert_eq!(s.primary().unwrap().vendor, Vendor::Nvidia);
        assert!(s.has_amd());
    }

    #[test]
    fn rdna4_detection() {
        // By name.
        assert!(is_rdna4(None, "AMD Radeon RX 9070 XT"));
        assert!(is_rdna4(None, "AMD Radeon RX 9060 XT"));
        assert!(is_rdna4(None, "AMD Radeon RX 9070M"));
        assert!(is_rdna4(None, "AMD Radeon AI PRO R9700"));
        assert!(!is_rdna4(None, "AMD Radeon RX 7900 XT"));
        assert!(!is_rdna4(None, "AMD Radeon R9 290"));
        assert!(!is_rdna4(None, "AMD Radeon RX 590"));
        // By device id, whatever the name says.
        assert!(is_rdna4(Some(0x7551), "Radeon Graphics"));
        assert!(is_rdna4(Some(0x7590), ""));
        assert!(!is_rdna4(Some(0x744C), "AMD Radeon RX 7900 XTX"));

        // Matching only "9050", "9060" and "9070" in the name missed the R9700.
        let s = GpuSummary::new(vec![facts(
            "AMD Radeon AI PRO R9700",
            r"PCI\VEN_1002&DEV_7551",
        )]);
        assert!(s.has_rdna4());
        let s = GpuSummary::new(vec![facts(
            "AMD Radeon RX 7900 XTX",
            r"PCI\VEN_1002&DEV_744C",
        )]);
        assert!(!s.has_rdna4());
    }

    #[test]
    fn class_profile_parsing() {
        let mut f = facts("x", r"PCI\VEN_1002&DEV_744C");
        f.driver_key = r"{4d36e968-e325-11ce-bfc1-08002be10318}\0001".into();
        assert_eq!(classify(f).class_profile(), Some("0001"));
    }
}
