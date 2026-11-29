//! Memory list operations (the behavior Game Mode obtained by downloading
//! `EmptyStandbyList.exe`), implemented natively via `NtSetSystemInformation`.

/// `SYSTEM_MEMORY_LIST_COMMAND` values for `SystemMemoryListInformation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemoryCommand {
    EmptyWorkingSets,
    FlushModifiedList,
    PurgeStandbyList,
    PurgeLowPriorityStandbyList,
}

impl MemoryCommand {
    pub const ALL: [MemoryCommand; 4] = [
        MemoryCommand::PurgeStandbyList,
        MemoryCommand::PurgeLowPriorityStandbyList,
        MemoryCommand::FlushModifiedList,
        MemoryCommand::EmptyWorkingSets,
    ];

    pub fn code(self) -> u32 {
        match self {
            MemoryCommand::EmptyWorkingSets => 2,
            MemoryCommand::FlushModifiedList => 3,
            MemoryCommand::PurgeStandbyList => 4,
            MemoryCommand::PurgeLowPriorityStandbyList => 5,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MemoryCommand::EmptyWorkingSets => "Empty working sets",
            MemoryCommand::FlushModifiedList => "Flush modified page list",
            MemoryCommand::PurgeStandbyList => "Purge standby list",
            MemoryCommand::PurgeLowPriorityStandbyList => "Purge low-priority standby list",
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            MemoryCommand::EmptyWorkingSets => {
                "Trims every process's working set to the page lists. Programs fault pages back in as needed."
            }
            MemoryCommand::FlushModifiedList => {
                "Writes modified pages to disk so they move to the standby list."
            }
            MemoryCommand::PurgeStandbyList => {
                "Frees all cached standby pages. The same as EmptyStandbyList.exe standbylist."
            }
            MemoryCommand::PurgeLowPriorityStandbyList => {
                "Frees only priority-0 standby pages, keeping the more useful cache."
            }
        }
    }
}

/// Snapshot of physical memory page lists, in bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MemoryLists {
    pub total: u64,
    pub free: u64,
    pub zeroed: u64,
    pub modified: u64,
    /// Standby bytes per priority 0..=7.
    pub standby_by_priority: [u64; 8],
}

impl MemoryLists {
    pub fn standby(&self) -> u64 {
        self.standby_by_priority.iter().sum()
    }

    /// Free + zeroed, i.e. immediately usable without repurposing cache.
    pub fn free_total(&self) -> u64 {
        self.free + self.zeroed
    }

    pub fn in_use(&self) -> u64 {
        self.total
            .saturating_sub(self.free_total())
            .saturating_sub(self.standby())
            .saturating_sub(self.modified)
    }
}

pub fn format_bytes(b: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = b as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{b} B")
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(8 * 1024 * 1024 * 1024), "8.0 GB");
    }

    #[test]
    fn lists_math() {
        let m = MemoryLists {
            total: 100,
            free: 10,
            zeroed: 5,
            modified: 5,
            standby_by_priority: [10, 0, 0, 0, 0, 10, 0, 0],
        };
        assert_eq!(m.standby(), 20);
        assert_eq!(m.in_use(), 60);
    }
}
