//! Demo backend: realistic sample data and in-memory writes. Mirrors the
//! public API the UI uses from the Windows `sys` module.

use crate::core::gpu::{AdapterFacts, GpuSummary};
use crate::core::tweaks::{self, Toggle};
use std::collections::HashMap;
use std::io;
use std::sync::{LazyLock, Mutex};

static DWORDS: LazyLock<Mutex<HashMap<String, Option<u32>>>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    m.insert("OverlayTestMode".into(), Some(5));
    m.insert("HwSchMode".into(), Some(2));
    Mutex::new(m)
});

fn get(name: &str) -> Option<u32> {
    DWORDS.lock().unwrap().get(name).copied().flatten()
}

fn put(name: &str, v: Option<u32>) {
    DWORDS.lock().unwrap().insert(name.into(), v);
}

pub fn gpus() -> io::Result<GpuSummary> {
    std::thread::sleep(std::time::Duration::from_millis(250));
    Ok(GpuSummary::new(vec![
        AdapterFacts {
            name: "AMD Radeon RX 7900 XTX".into(),
            driver_version: "32.0.21025.1024".into(),
            instance_id: r"PCI\VEN_1002&DEV_744C&SUBSYS_471E1849&REV_C8\6&2F6A1B3C&0&00000019"
                .into(),
            driver_files: "amdxx64.dll,amdxx64.dll,amdxx64.dll,amdxx64.dll".into(),
            problem_code: 0,
            memory_bytes: 24 * 1024 * 1024 * 1024,
            driver_key: r"{4d36e968-e325-11ce-bfc1-08002be10318}\0000".into(),
        },
        AdapterFacts {
            name: "AMD Radeon(TM) Graphics".into(),
            driver_version: "32.0.21025.1024".into(),
            instance_id: r"PCI\VEN_1002&DEV_164E&SUBSYS_88771043&REV_C9\4&1A2B3C4D&0&0041".into(),
            driver_files: "amdxx64.dll".into(),
            problem_code: 0,
            memory_bytes: 512 * 1024 * 1024,
            driver_key: r"{4d36e968-e325-11ce-bfc1-08002be10318}\0001".into(),
        },
    ]))
}

/// Demo system. `TUNEKIT_MOCK_BUILD` (e.g. `19044`) previews an older Windows,
/// with a GPU driver that lacks GPU scheduling.
pub fn platform() -> tweaks::Platform {
    match std::env::var("TUNEKIT_MOCK_BUILD")
        .ok()
        .and_then(|b| b.parse().ok())
    {
        Some(build) => tweaks::Platform {
            build: Some(build),
            gpu_scheduling: Some(false),
        },
        None => tweaks::Platform {
            build: Some(26100),
            gpu_scheduling: Some(true),
        },
    }
}

pub fn toggle_state(t: &Toggle) -> io::Result<bool> {
    Ok(t.is_on(get(t.field.unwrap_or(t.value))))
}

pub fn set_toggle(t: &Toggle, on: bool) -> io::Result<()> {
    put(
        t.field.unwrap_or(t.value),
        match t.target(on) {
            tweaks::DwordState::Set(v) => Some(v),
            tweaks::DwordState::Absent => None,
        },
    );
    Ok(())
}

pub fn tdr_level() -> io::Result<Option<u32>> {
    Ok(get("TdrLevel"))
}

pub fn set_tdr_level(value: Option<u32>) -> io::Result<()> {
    put("TdrLevel", value);
    Ok(())
}

pub mod shell {
    use std::io;
    use std::path::{Path, PathBuf};

    pub fn is_elevated() -> bool {
        true
    }
    pub use crate::core::model::OtherAccount;
    /// `TUNEKIT_MOCK_OTHER_ACCOUNT=1` previews running as another administrator.
    pub fn other_account() -> Option<OtherAccount> {
        std::env::var_os("TUNEKIT_MOCK_OTHER_ACCOUNT").map(|_| OtherAccount {
            running_as: r"DEMO-PC\Admin".into(),
            signed_in: r"DEMO-PC\Player".into(),
        })
    }
    /// Demo mode uses the Windows 11 default accent.
    pub fn accent_color() -> Option<[u8; 3]> {
        None
    }
    pub fn open_url(url: &str) {
        eprintln!("[demo] open {url}");
    }
    pub fn reboot() -> io::Result<()> {
        Err(io::Error::other("demo mode: restart skipped"))
    }
    pub fn restart_device(_id: &str) -> io::Result<()> {
        Ok(())
    }
    pub fn export_power_scheme(_guid: &str, _path: &Path) -> io::Result<()> {
        Ok(())
    }
    pub fn save_file_dialog(
        _frame: &eframe::Frame,
        file_name: &str,
        _filter: &str,
        _ext: &str,
    ) -> Option<PathBuf> {
        Some(std::env::temp_dir().join(file_name))
    }
    pub fn pick_program_dialog() -> Option<PathBuf> {
        Some(r"C:\Games\Example\example.exe".into())
    }
}

pub mod amd {
    use crate::core::dx::DxProfile;
    pub use crate::core::model::{DxStatus, DxSwitch, ShaderCacheStatus, UlpsState};
    use crate::core::shader_cache::{Decoded, ShaderCache};
    use std::io;

    pub fn ulps_state() -> UlpsState {
        UlpsState::Enabled
    }
    pub fn set_ulps(_on: bool) -> io::Result<usize> {
        Ok(2)
    }
    pub fn shader_cache_status() -> io::Result<Option<ShaderCacheStatus>> {
        Ok(Some(ShaderCacheStatus {
            profiles: 2,
            current: Decoded::Default,
        }))
    }
    pub fn set_shader_cache(_m: ShaderCache) -> io::Result<()> {
        Ok(())
    }
    pub fn dx_status() -> Option<DxStatus> {
        Some(DxStatus {
            current: Some(DxProfile::NaviDx11),
            available: [true, true, false, false],
            profiles: vec!["0000".into()],
        })
    }
    pub fn set_dx_profile(_p: DxProfile) -> DxSwitch {
        DxSwitch {
            changed: vec!["0000".into()],
            error: None,
        }
    }
    pub fn legacy_radeon_settings_present() -> bool {
        true
    }
    pub fn neutralize_legacy_radeon_settings() -> io::Result<()> {
        Ok(())
    }
}

pub mod irq {
    pub use crate::core::model::{DEVICE_POLICIES, DEVICE_PRIORITIES, PciDevice};
    use std::io;
    use std::sync::{LazyLock, Mutex};

    // Writes are kept in memory so exports reflect edits, as on Windows.
    static DEVICES: LazyLock<Mutex<Vec<PciDevice>>> = LazyLock::new(|| Mutex::new(sample()));

    fn dev(name: &str, svc: &str, hw: &str, support: u32, max: u32, msi: Option<u32>) -> PciDevice {
        PciDevice {
            search_text: Default::default(),
            hardware_key: hw.into(),
            path: format!(r"SYSTEM\CurrentControlSet\Enum\PCI\{hw}\4&1d2c3b4a&0&0008"),
            instance_id: format!(r"PCI\{hw}\4&1d2c3b4a&0&0008"),
            name: name.into(),
            service: svc.into(),
            device_priority: None,
            device_policy: None,
            assignment_set_override: None,
            msi_supported: msi,
            message_number_limit: None,
            interrupt_support: Some(support),
            max_message_limit: Some(max),
        }
    }

    fn sample() -> Vec<PciDevice> {
        let mut v = vec![
            dev(
                "AMD Radeon RX 7900 XTX",
                "amdkmdag",
                "VEN_1002&DEV_744C&SUBSYS_471E1849&REV_C8",
                7,
                4,
                Some(1),
            ),
            dev(
                "High Definition Audio Controller",
                "HDAudBus",
                "VEN_1002&DEV_AB30&SUBSYS_AB301002&REV_00",
                3,
                1,
                None,
            ),
            dev(
                "Standard NVM Express Controller",
                "stornvme",
                "VEN_144D&DEV_A80A&SUBSYS_A801144D&REV_00",
                7,
                130,
                Some(1),
            ),
            dev(
                "Intel(R) Ethernet Controller I226-V",
                "e2fexpress",
                "VEN_8086&DEV_125C&SUBSYS_88671043&REV_04",
                7,
                5,
                Some(1),
            ),
            dev(
                "AMD USB 3.10 eXtensible Host Controller",
                "USBXHCI",
                "VEN_1022&DEV_15B6&SUBSYS_88771043&REV_00",
                7,
                8,
                Some(1),
            ),
            dev(
                "High Definition Audio Controller",
                "HDAudBus",
                "VEN_1022&DEV_15E3&SUBSYS_88771043&REV_00",
                3,
                1,
                Some(0),
            ),
            dev(
                "PCI Express Root Port",
                "pci",
                "VEN_1022&DEV_14DB&SUBSYS_14531022&REV_00",
                3,
                1,
                Some(1),
            ),
            dev(
                "AMD SMBus",
                "",
                "VEN_1022&DEV_790B&SUBSYS_88771043&REV_71",
                1,
                0,
                None,
            ),
        ];
        v[0].device_priority = Some(3);
        v[0].device_policy = Some(4);
        v[0].assignment_set_override = Some(0b100);
        v.sort_by_key(|d| d.name.to_lowercase());
        v
    }

    pub fn devices() -> io::Result<Vec<PciDevice>> {
        Ok(DEVICES.lock().unwrap().clone())
    }
    pub fn set_optional_dword(path: &str, name: &str, v: Option<u32>) -> io::Result<()> {
        let mut devices = DEVICES.lock().unwrap();
        let Some(d) = devices
            .iter_mut()
            .find(|d| d.msi_path() == path || d.affinity_path() == path)
        else {
            return Ok(());
        };
        match name {
            "MSISupported" => d.msi_supported = v,
            "MessageNumberLimit" => d.message_number_limit = v,
            "DevicePriority" => d.device_priority = v,
            "DevicePolicy" => d.device_policy = v,
            _ => (),
        }
        Ok(())
    }
    pub fn set_mask(path: &str, name: &str, m: Option<u64>) -> io::Result<()> {
        let m = m.filter(|&m| m != 0);
        match name {
            "AssignmentSetOverride" => {
                let mut devices = DEVICES.lock().unwrap();
                if let Some(d) = devices.iter_mut().find(|d| d.affinity_path() == path) {
                    d.assignment_set_override = m;
                }
            }
            "ReservedCpuSets" => super::policy::store_reserved_cpu_sets(m),
            "SmallProcessorMask" => super::policy::set_small_processor_mask(m)?,
            _ => (),
        }
        Ok(())
    }
}

pub mod display {
    pub use crate::core::model::{
        Display, MPO_CAP_NAMES, MpoCaps, output_label, pixel_format_label, rotation_label,
        scaling_label,
    };
    use std::io;

    pub fn displays() -> io::Result<Vec<Display>> {
        Ok(vec![
            Display {
                monitor_name: "LG ULTRAGEAR".into(),
                monitor_path: r"\\?\DISPLAY#GSM5BBF#5&2c03a83e&0&UID4353#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}".into(),
                adapter_path: r"\\?\PCI#VEN_1002&DEV_744C".into(),
                gdi_name: r"\\.\DISPLAY1".into(),
                output: 10,
                rotation: 1,
                scaling: 1,
                refresh_hz: 165.0,
                hsync_khz: Some(254.1),
                pixel_rate_mhz: Some(645.01),
                resolution: Some((2560, 1440)),
                pixel_format: Some(4),
                mpo: Ok(MpoCaps { max_planes: 4, max_rgb_planes: 2, max_yuv_planes: 2, max_stretch: 8.0, max_shrink: 0.25, flags: 0b1011_0111_0011 }),
            },
            Display {
                monitor_name: "DELL U2723QE".into(),
                monitor_path: r"\\?\DISPLAY#DELA1F2#5&2c03a83e&0&UID4354#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}".into(),
                adapter_path: r"\\?\PCI#VEN_1002&DEV_744C".into(),
                gdi_name: r"\\.\DISPLAY2".into(),
                output: 5,
                rotation: 1,
                scaling: 128,
                refresh_hz: 59.997,
                hsync_khz: Some(133.3),
                pixel_rate_mhz: Some(533.25),
                resolution: Some((3840, 2160)),
                pixel_format: Some(4),
                mpo: Ok(MpoCaps { max_planes: 1, max_rgb_planes: 1, max_yuv_planes: 0, max_stretch: 1.0, max_shrink: 1.0, flags: 0 }),
            },
        ])
    }
}

pub mod power {
    pub use crate::core::model::{Guid, Kind, NO_SUBGROUP, PowerState, Scheme, Setting};
    use std::io;

    fn opts(o: &[&str]) -> Kind {
        Kind::Options(
            o.iter()
                .enumerate()
                .map(|(i, n)| (i as u32, (*n).to_string(), String::new()))
                .collect(),
        )
    }

    fn s(sub: &str, name: &str, kind: Kind, ac: u32, dc: u32, n: u128) -> Setting {
        Setting {
            guid: Guid(0x1000 + n),
            subgroup: Guid(n >> 4),
            search_text: Default::default(),
            subgroup_name: sub.into(),
            name: name.into(),
            description: format!("Controls {}.", name.to_lowercase()),
            kind,
            ac,
            dc,
        }
    }

    pub fn load() -> io::Result<PowerState> {
        std::thread::sleep(std::time::Duration::from_millis(400));
        let pct = |_| Kind::Range {
            min: 0,
            max: 100,
            increment: 1,
            unit: "%".into(),
        };
        let settings = vec![
            s(
                "Processor power management",
                "Minimum processor state",
                pct(()),
                5,
                5,
                0x10,
            ),
            s(
                "Processor power management",
                "Maximum processor state",
                pct(()),
                100,
                100,
                0x11,
            ),
            s(
                "Processor power management",
                "Processor performance boost mode",
                opts(&[
                    "Disabled",
                    "Enabled",
                    "Aggressive",
                    "Efficient Enabled",
                    "Efficient Aggressive",
                ]),
                2,
                1,
                0x12,
            ),
            s(
                "Processor power management",
                "Processor idle disable",
                opts(&["Enable idle", "Disable idle"]),
                0,
                0,
                0x13,
            ),
            s(
                "PCI Express",
                "Link State Power Management",
                opts(&["Off", "Moderate power savings", "Maximum power savings"]),
                0,
                2,
                0x20,
            ),
            s(
                "USB settings",
                "USB selective suspend setting",
                opts(&["Disabled", "Enabled"]),
                1,
                1,
                0x30,
            ),
            s(
                "Hard disk",
                "Turn off hard disk after",
                Kind::Range {
                    min: 0,
                    max: u32::MAX,
                    increment: 1,
                    unit: "Seconds".into(),
                },
                1200,
                600,
                0x40,
            ),
        ];
        Ok(PowerState {
            active: Guid(0x381b4222_f694_41f0_9685_ff5bb260df2e),
            schemes: vec![
                Scheme {
                    guid: Guid(0x381b4222_f694_41f0_9685_ff5bb260df2e),
                    name: "Balanced".into(),
                    settings: settings.clone(),
                    unreadable: Vec::new(),
                },
                Scheme {
                    guid: Guid(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c),
                    name: "High performance".into(),
                    settings,
                    unreadable: Vec::new(),
                },
            ],
        })
    }

    pub fn set_active(_g: Guid) -> io::Result<()> {
        Ok(())
    }
    pub fn reapply_if_active(_g: Guid) -> io::Result<()> {
        Ok(())
    }
    pub fn write_value(_g: Guid, _s: &Setting, _ac: bool, _v: u32) -> io::Result<()> {
        Ok(())
    }
}

pub mod policy {
    use crate::core::compat::Layers;
    pub use crate::core::model::{
        CPU_PRIORITIES, CompatEntry, IO_PRIORITIES, IfeoEntry, KGROUP_PATH, PAGE_PRIORITIES,
        Scheduling, normalize_image,
    };
    use crate::core::tweaks::Root;
    use std::io;
    use std::sync::{LazyLock, Mutex};

    // Writes are kept in memory so exports reflect edits, as on Windows.
    static IFEO: LazyLock<Mutex<Vec<IfeoEntry>>> = LazyLock::new(|| Mutex::new(ifeo_sample()));
    static SCHEDULING: LazyLock<Mutex<Scheduling>> = LazyLock::new(|| {
        Mutex::new(Scheduling {
            reserved_cpu_sets: Ok(Some(0b11)),
            small_processor_mask: Ok(None),
        })
    });
    static COMPAT: LazyLock<Mutex<Vec<CompatEntry>>> =
        LazyLock::new(|| Mutex::new(compat_sample()));

    fn ifeo_sample() -> Vec<IfeoEntry> {
        vec![
            IfeoEntry {
                image: "audiodg.exe".into(),
                cpu_priority: Some(3),
                io_priority: None,
                page_priority: None,
            },
            IfeoEntry {
                image: "cs2.exe".into(),
                cpu_priority: Some(3),
                io_priority: Some(3),
                page_priority: Some(5),
            },
            IfeoEntry {
                image: "searchindexer.exe".into(),
                cpu_priority: Some(1),
                io_priority: Some(0),
                page_priority: Some(1),
            },
        ]
    }
    pub fn ifeo_entries() -> io::Result<Vec<IfeoEntry>> {
        let mut v = IFEO.lock().unwrap().clone();
        v.sort_by_cached_key(|e| e.image.to_lowercase());
        Ok(v)
    }
    pub fn add_ifeo(image: &str) -> io::Result<()> {
        let mut entries = IFEO.lock().unwrap();
        if let Some(e) = entries.iter().find(|e| e.image.eq_ignore_ascii_case(image)) {
            if e.cpu_priority.is_some() || e.io_priority.is_some() || e.page_priority.is_some() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "Existing priority overrides found. Refresh the list.",
                ));
            }
            return Ok(());
        }
        entries.push(IfeoEntry {
            image: image.into(),
            cpu_priority: None,
            io_priority: None,
            page_priority: None,
        });
        Ok(())
    }
    pub fn remove_ifeo(image: &str) -> io::Result<()> {
        IFEO.lock()
            .unwrap()
            .retain(|e| !e.image.eq_ignore_ascii_case(image));
        Ok(())
    }
    pub fn set_ifeo_value(e: &IfeoEntry, name: &str, v: Option<u32>) -> io::Result<()> {
        let mut entries = IFEO.lock().unwrap();
        let Some(entry) = entries
            .iter_mut()
            .find(|x| x.image.eq_ignore_ascii_case(&e.image))
        else {
            return Ok(());
        };
        match name {
            "CpuPriorityClass" => entry.cpu_priority = v,
            "IoPriority" => entry.io_priority = v,
            "PagePriority" => entry.page_priority = v,
            _ => (),
        }
        Ok(())
    }
    pub(super) fn store_reserved_cpu_sets(m: Option<u64>) {
        SCHEDULING.lock().unwrap().reserved_cpu_sets = Ok(m.filter(|&m| m != 0));
    }
    pub fn set_small_processor_mask(m: Option<u64>) -> io::Result<()> {
        SCHEDULING.lock().unwrap().small_processor_mask = Ok(m.filter(|&m| m != 0));
        Ok(())
    }
    pub fn scheduling() -> io::Result<Scheduling> {
        Ok(SCHEDULING.lock().unwrap().clone())
    }
    pub fn compat_entries() -> io::Result<Vec<CompatEntry>> {
        Ok(COMPAT.lock().unwrap().clone())
    }
    fn compat_sample() -> Vec<CompatEntry> {
        vec![
            CompatEntry {
                root: Root::CurrentUser,
                program: r"C:\Program Files (x86)\Steam\steamapps\common\Game\Game.exe".into(),
                layers: Layers::parse("~ DISABLEDXMAXIMIZEDWINDOWEDMODE HIGHDPIAWARE"),
            },
            CompatEntry {
                root: Root::LocalMachine,
                program: r"C:\Tools\legacy.exe".into(),
                layers: Layers::parse("~ RUNASADMIN WINXPSP3"),
            },
        ]
    }
    pub fn write_compat(e: &CompatEntry) -> io::Result<()> {
        let mut entries = COMPAT.lock().unwrap();
        match entries
            .iter_mut()
            .find(|x| x.root == e.root && x.program.eq_ignore_ascii_case(&e.program))
        {
            Some(x) => x.layers = e.layers.clone(),
            None => entries.push(e.clone()),
        }
        Ok(())
    }
    pub fn delete_compat(e: &CompatEntry) -> io::Result<()> {
        COMPAT
            .lock()
            .unwrap()
            .retain(|x| !(x.root == e.root && x.program.eq_ignore_ascii_case(&e.program)));
        Ok(())
    }
    pub fn processor_count() -> u32 {
        16
    }
}

pub mod memory {
    use crate::core::memory::{MemoryCommand, MemoryLists};
    use std::io;

    const GB: u64 = 1024 * 1024 * 1024;

    pub fn run(_c: MemoryCommand) -> io::Result<()> {
        Ok(())
    }
    pub fn lists() -> io::Result<MemoryLists> {
        Ok(MemoryLists {
            total: 32 * GB,
            free: GB / 2,
            zeroed: 2 * GB,
            modified: GB / 3,
            standby_by_priority: [GB, GB / 2, GB, 0, 0, 3 * GB, 2 * GB, GB / 4],
        })
    }

    pub struct Hotkey;
    impl Hotkey {
        pub fn register(_m: u32, _vk: u32, _f: impl Fn() + Send + 'static) -> io::Result<Self> {
            Ok(Hotkey)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{irq, policy};

    // Exports read the backend afresh, so demo writes must be kept.
    #[test]
    fn demo_writes_are_kept_for_exports() {
        let cs2 = policy::ifeo_entries()
            .unwrap()
            .into_iter()
            .find(|e| e.image == "cs2.exe")
            .unwrap();
        policy::set_ifeo_value(&cs2, "CpuPriorityClass", Some(2)).unwrap();
        let cs2 = policy::ifeo_entries()
            .unwrap()
            .into_iter()
            .find(|e| e.image == "cs2.exe")
            .unwrap();
        assert_eq!(cs2.cpu_priority, Some(2));

        policy::add_ifeo("demo-test.exe").unwrap();
        assert!(
            policy::ifeo_entries()
                .unwrap()
                .iter()
                .any(|e| e.image == "demo-test.exe")
        );
        policy::remove_ifeo("demo-test.exe").unwrap();
        assert!(
            !policy::ifeo_entries()
                .unwrap()
                .iter()
                .any(|e| e.image == "demo-test.exe")
        );

        let nvme = irq::devices()
            .unwrap()
            .into_iter()
            .find(|d| d.service == "stornvme")
            .unwrap();
        irq::set_optional_dword(&nvme.msi_path(), "MessageNumberLimit", Some(8)).unwrap();
        irq::set_mask(&nvme.affinity_path(), "AssignmentSetOverride", Some(0b10)).unwrap();
        let nvme = irq::devices()
            .unwrap()
            .into_iter()
            .find(|d| d.service == "stornvme")
            .unwrap();
        assert_eq!(nvme.message_number_limit, Some(8));
        assert_eq!(nvme.assignment_set_override, Some(0b10));

        policy::set_small_processor_mask(Some(0b1100)).unwrap();
        assert_eq!(
            policy::scheduling().unwrap().small_processor_mask,
            Ok(Some(0b1100))
        );
    }
}
