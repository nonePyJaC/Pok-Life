//! Local calendar helpers. Saves keep UTC seconds; only display and day grouping use the offset.

/// Seconds east of UTC for the current Windows time zone, including daylight saving.
#[cfg(windows)]
pub(crate) fn local_offset() -> i64 {
    use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    let mut info: TIME_ZONE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: the out pointer refers to a properly sized, writable structure.
    let bias = match unsafe { GetTimeZoneInformation(&mut info) } {
        1 => info.Bias + info.StandardBias,
        2 => info.Bias + info.DaylightBias,
        u32::MAX => 0,
        _ => info.Bias,
    };
    -i64::from(bias) * 60
}

#[cfg(not(windows))]
pub(crate) fn local_offset() -> i64 {
    0
}

/// Local day number used to merge repeated diary events.
pub(crate) fn day(at: i64, offset: i64) -> i64 {
    (at + offset).div_euclid(86_400)
}

/// `(year, month, day, hour, minute)` in the given offset.
pub(crate) fn civil(at: i64, offset: i64) -> (i64, u32, u32, u32, u32) {
    let local = at + offset;
    let days = local.div_euclid(86_400);
    let secs = local.rem_euclid(86_400);
    // Howard Hinnant's days-to-civil algorithm.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d, (secs / 3600) as u32, (secs / 60 % 60) as u32)
}

pub(crate) fn date(at: i64, offset: i64) -> String {
    let (y, m, d, _, _) = civil(at, offset);
    format!("{y:04}-{m:02}-{d:02}")
}

pub(crate) fn time(at: i64, offset: i64) -> String {
    let (_, _, _, h, min) = civil(at, offset);
    format!("{h:02}:{min:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates_follow_the_local_offset() {
        assert_eq!(civil(0, 0), (1970, 1, 1, 0, 0));
        // 2026-12-10 23:30 UTC is already the 11th in UTC+8.
        let at = 1_796_945_400;
        assert_eq!(date(at, 0), "2026-12-10");
        assert_eq!(date(at, 8 * 3600), "2026-12-11");
        assert_eq!(time(at, 8 * 3600), "07:30");
        assert_ne!(day(at, 0), day(at, 8 * 3600));
        assert_eq!(civil(951_782_400, 0).1, 2, "leap day 2000-02-29");
        assert_eq!(civil(951_782_400, 0).2, 29);
    }
}
