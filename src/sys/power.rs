//! Power schemes and every (including hidden) power setting via powrprof.

pub use crate::core::model::{Guid, Kind, NO_SUBGROUP, PowerState, Scheme, Setting};
use std::io;
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, LocalFree};
use windows_sys::Win32::System::Power::*;
use windows_sys::core::GUID;

impl Guid {
    pub(crate) fn sys(self) -> GUID {
        GUID::from_u128(self.0)
    }

    pub(crate) fn from_sys(g: &GUID) -> Self {
        let mut v =
            (u128::from(g.data1) << 96) | (u128::from(g.data2) << 80) | (u128::from(g.data3) << 64);
        for (i, b) in g.data4.iter().enumerate() {
            v |= u128::from(*b) << (8 * (7 - i));
        }
        Guid(v)
    }
}

fn check(r: u32) -> io::Result<()> {
    if r == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(r as i32))
    }
}

fn opt_ptr(g: Option<&GUID>) -> *const GUID {
    g.map_or(std::ptr::null(), std::ptr::from_ref)
}

/// Reads a UTF-16 string from a powrprof "size query then fill" API.
fn read_string(f: impl Fn(*mut u8, *mut u32) -> u32) -> io::Result<String> {
    let mut size = 0u32;
    let r = f(std::ptr::null_mut(), &mut size);
    if r == ERROR_FILE_NOT_FOUND {
        return Ok(String::new());
    }
    check(r)?;
    let mut buf = vec![0u8; size as usize];
    let r = f(buf.as_mut_ptr(), &mut size);
    if r == ERROR_FILE_NOT_FOUND {
        return Ok(String::new());
    }
    check(r)?;
    Ok(super::registry::decode_sz(&buf))
}

fn enumerate(
    scheme: Option<&GUID>,
    subgroup: Option<&GUID>,
    access: POWER_DATA_ACCESSOR,
) -> io::Result<Vec<GUID>> {
    let mut out = Vec::new();
    for i in 0.. {
        let mut g = GUID::from_u128(0);
        let mut size = size_of::<GUID>() as u32;
        // SAFETY: buffer is one GUID, size passed accordingly.
        let r = unsafe {
            PowerEnumerate(
                std::ptr::null_mut(),
                opt_ptr(scheme),
                opt_ptr(subgroup),
                access,
                i,
                (&raw mut g).cast(),
                &mut size,
            )
        };
        if r == ERROR_NO_MORE_ITEMS {
            break;
        }
        check(r)?;
        out.push(g);
    }
    Ok(out)
}

fn metadata_error(field: &str, error: io::Error, fallback: String) -> String {
    crate::trace::mark(&format!("Power {field}: {error}"));
    fallback
}
fn friendly_name(scheme: Option<&GUID>, subgroup: Option<&GUID>, setting: Option<&GUID>) -> String {
    read_string(|b, s| unsafe {
        PowerReadFriendlyName(
            std::ptr::null_mut(),
            opt_ptr(scheme),
            opt_ptr(subgroup),
            opt_ptr(setting),
            b,
            s,
        )
    })
    .unwrap_or_else(|e| {
        metadata_error(
            "name",
            e,
            setting
                .or(subgroup)
                .or(scheme)
                .map(Guid::from_sys)
                .map(|g| g.to_string())
                .unwrap_or_else(|| "Unknown".into()),
        )
    })
}

/// Reads every setting of one subgroup (`None`: settings outside any subgroup).
/// A setting that can't be read is listed in `unreadable` and left out, so one
/// odd setting (from a driver or an older Windows) doesn't hide all the others.
fn settings(
    scheme: &GUID,
    subgroup: Option<&GUID>,
    subgroup_name: &str,
    out: &mut Vec<Setting>,
    unreadable: &mut Vec<String>,
) -> io::Result<()> {
    for setting in enumerate(Some(scheme), subgroup, ACCESS_INDIVIDUAL_SETTING)? {
        match read_setting(scheme, subgroup, subgroup_name, setting) {
            Ok(s) => out.push(s),
            Err(e) => {
                let name = friendly_name(Some(scheme), subgroup, Some(&setting));
                let what = if name.is_empty() {
                    Guid::from_sys(&setting).to_string()
                } else {
                    name
                };
                unreadable.push(format!("{subgroup_name} / {what}: {e}"));
            }
        }
    }
    Ok(())
}

fn read_setting(
    scheme: &GUID,
    subgroup: Option<&GUID>,
    subgroup_name: &str,
    setting: GUID,
) -> io::Result<Setting> {
    let sg = opt_ptr(subgroup);
    let (mut ac, mut dc) = (0u32, 0u32);
    // SAFETY: valid GUID pointers and out params throughout.
    unsafe {
        check(PowerReadACValueIndex(
            std::ptr::null_mut(),
            scheme,
            sg,
            &setting,
            &mut ac,
        ))?;
        check(PowerReadDCValueIndex(
            std::ptr::null_mut(),
            scheme,
            sg,
            &setting,
            &mut dc,
        ))?;
    }
    let description = read_string(|b, s| unsafe {
        PowerReadDescription(std::ptr::null_mut(), scheme, sg, &setting, b, s)
    })
    .unwrap_or_else(|e| metadata_error("description", e, "Description unavailable".into()));

    let mut min = 0u32;
    let kind = if unsafe { PowerReadValueMin(std::ptr::null_mut(), sg, &setting, &mut min) } == 0 {
        let (mut max, mut inc) = (0u32, 0u32);
        unsafe {
            check(PowerReadValueMax(
                std::ptr::null_mut(),
                sg,
                &setting,
                &mut max,
            ))?;
            check(PowerReadValueIncrement(
                std::ptr::null_mut(),
                sg,
                &setting,
                &mut inc,
            ))?;
        }
        let unit = read_string(|b, s| unsafe {
            PowerReadValueUnitsSpecifier(std::ptr::null_mut(), sg, &setting, b, s)
        })
        .unwrap_or_else(|e| metadata_error("unit", e, String::new()));
        Kind::Range {
            min,
            max,
            increment: inc.max(1),
            unit,
        }
    } else {
        let mut options = Vec::new();
        for i in 0.. {
            let mut size = 0u32;
            let r = unsafe {
                PowerReadPossibleFriendlyName(
                    std::ptr::null_mut(),
                    sg,
                    &setting,
                    i,
                    std::ptr::null_mut(),
                    &mut size,
                )
            };
            if r != 0 {
                break;
            }
            let name = read_string(|b, s| unsafe {
                PowerReadPossibleFriendlyName(std::ptr::null_mut(), sg, &setting, i, b, s)
            })
            .unwrap_or_else(|e| metadata_error("option", e, i.to_string()));
            let desc = read_string(|b, s| unsafe {
                PowerReadPossibleDescription(std::ptr::null_mut(), sg, &setting, i, b, s)
            })
            .unwrap_or_else(|e| {
                metadata_error("option description", e, "Description unavailable".into())
            });
            options.push((i, name, desc));
        }
        Kind::Options(options)
    };

    Ok(Setting {
        guid: Guid::from_sys(&setting),
        subgroup: subgroup.map_or(NO_SUBGROUP, Guid::from_sys),
        search_text: Default::default(),
        subgroup_name: subgroup_name.to_string(),
        name: friendly_name(Some(scheme), subgroup, Some(&setting)),
        description,
        kind,
        ac,
        dc,
    })
}

pub fn load() -> io::Result<PowerState> {
    let mut schemes = Vec::new();
    for scheme in enumerate(None, None, ACCESS_SCHEME)? {
        let (mut list, mut unreadable) = (Vec::new(), Vec::new());
        if let Err(e) = settings(&scheme, None, "General", &mut list, &mut unreadable) {
            unreadable.push(format!("General: {e}"));
        }
        match enumerate(Some(&scheme), None, ACCESS_SUBGROUP) {
            Ok(subgroups) => {
                for sg in subgroups {
                    let name = friendly_name(Some(&scheme), Some(&sg), None);
                    if let Err(e) = settings(&scheme, Some(&sg), &name, &mut list, &mut unreadable)
                    {
                        unreadable.push(format!("{name}: {e}"));
                    }
                }
            }
            Err(e) => unreadable.push(format!("Subgroups: {e}")),
        }
        schemes.push(Scheme {
            guid: Guid::from_sys(&scheme),
            name: friendly_name(Some(&scheme), None, None),
            settings: list,
            unreadable,
        });
    }
    let active = active_scheme()?;
    Ok(PowerState { active, schemes })
}

/// The plan Windows has active right now.
fn active_scheme() -> io::Result<Guid> {
    let mut active: *mut GUID = std::ptr::null_mut();
    // SAFETY: powrprof allocates the GUID; we copy it and free it with LocalFree.
    unsafe {
        check(PowerGetActiveScheme(std::ptr::null_mut(), &mut active))?;
        let g = Guid::from_sys(&*active);
        LocalFree(active.cast());
        Ok(g)
    }
}

pub fn set_active(scheme: Guid) -> io::Result<()> {
    let g = scheme.sys();
    // SAFETY: valid GUID pointer.
    check(unsafe { PowerSetActiveScheme(std::ptr::null_mut(), &g) })
}

/// Re-applies `scheme` if it is the active plan, so a value just written to it
/// takes effect immediately. Asks Windows which plan is active instead of
/// trusting what was active when the page loaded: if the plan was switched
/// since, re-applying the old one would switch it back.
pub fn reapply_if_active(scheme: Guid) -> io::Result<()> {
    if active_scheme()? == scheme {
        set_active(scheme)
    } else {
        Ok(())
    }
}

/// Writes an AC or DC value index to the plan. Follow with
/// [`reapply_if_active`] so a change to the active plan applies now.
pub fn write_value(scheme: Guid, s: &Setting, ac: bool, value: u32) -> io::Result<()> {
    let (scheme_g, setting_g, subgroup_g) = (scheme.sys(), s.guid.sys(), s.subgroup.sys());
    let sg = if s.subgroup == NO_SUBGROUP {
        std::ptr::null()
    } else {
        &raw const subgroup_g
    };
    let (scheme, setting) = (&scheme_g, &setting_g);
    // SAFETY: valid GUID pointers.
    let r = unsafe {
        if ac {
            PowerWriteACValueIndex(std::ptr::null_mut(), scheme, sg, setting, value)
        } else {
            PowerWriteDCValueIndex(std::ptr::null_mut(), scheme, sg, setting, value)
        }
    };
    check(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_round_trip_and_format() {
        let g = Guid(0x381b4222_f694_41f0_9685_ff5bb260df2e);
        assert_eq!(Guid::from_sys(&g.sys()), g);
        assert_eq!(g.to_string(), "381b4222-f694-41f0-9685-ff5bb260df2e");
    }
}
