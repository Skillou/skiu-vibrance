//! Fuseau horaire de Windows.

use windows_sys::Win32::System::Time::{
    GetTimeZoneInformation, TIME_ZONE_ID_INVALID, TIME_ZONE_INFORMATION,
};

/// Valeur renvoyee par `GetTimeZoneInformation` pendant l'heure d'ete.
const DAYLIGHT: u32 = 2;

/// Decalage actuel entre l'heure locale et l'heure UTC, en minutes (60 = UTC+1).
pub fn utc_offset_minutes() -> i32 {
    unsafe {
        let mut tz: TIME_ZONE_INFORMATION = core::mem::zeroed();
        let id = GetTimeZoneInformation(&mut tz);
        if id == TIME_ZONE_ID_INVALID {
            return 0;
        }
        let season = if id == DAYLIGHT {
            tz.DaylightBias
        } else {
            tz.StandardBias
        };
        -(tz.Bias + season)
    }
}
