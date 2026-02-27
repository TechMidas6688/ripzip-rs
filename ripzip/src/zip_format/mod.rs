pub mod central_dir;
pub mod crc;
pub mod eocd;
pub mod local_header;
pub mod zip64;

// ZIP signature constants
pub const LOCAL_FILE_HEADER_SIGNATURE: u32 = 0x04034b50;
pub const CENTRAL_DIR_HEADER_SIGNATURE: u32 = 0x02014b50;
pub const EOCD_SIGNATURE: u32 = 0x06054b50;
pub const ZIP64_EOCD_SIGNATURE: u32 = 0x06064b50;
pub const ZIP64_EOCD_LOCATOR_SIGNATURE: u32 = 0x07064b50;
pub const DATA_DESCRIPTOR_SIGNATURE: u32 = 0x08074b50;
pub const ZIP64_EXTRA_FIELD_TAG: u16 = 0x0001;

// Compression methods
pub const COMPRESSION_STORED: u16 = 0;
pub const COMPRESSION_DEFLATED: u16 = 8;
pub const COMPRESSION_ZSTD: u16 = 93;

// Version made by / needed to extract
pub const VERSION_MADE_BY: u16 = 63; // 6.3 = ZIP64
pub const VERSION_NEEDED_DEFLATE: u16 = 20; // 2.0
pub const VERSION_NEEDED_ZIP64: u16 = 45; // 4.5
pub const VERSION_NEEDED_ZSTD: u16 = 63; // 6.3

// MS-DOS external attributes for directories
pub const EXTERNAL_ATTR_DIR: u32 = 0x10;
pub const EXTERNAL_ATTR_FILE: u32 = 0x00;

/// Convert a SystemTime to MS-DOS date/time format.
pub fn datetime_to_msdos(time: std::time::SystemTime) -> (u16, u16) {
    use std::time::UNIX_EPOCH;

    let duration = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = duration.as_secs();

    // Simple conversion: extract year/month/day/hour/min/sec from unix timestamp
    // This is a simplified approach — good enough for ZIP timestamps
    let days = (secs / 86400) as i64;
    let time_of_day = secs % 86400;

    let hour = (time_of_day / 3600) as u16;
    let minute = ((time_of_day % 3600) / 60) as u16;
    let second = ((time_of_day % 60) / 2) as u16; // DOS has 2-second resolution

    // Days since 1970-01-01 to year/month/day
    let (year, month, day) = days_to_ymd(days);

    // DOS date: bits 15-9 = year-1980, bits 8-5 = month, bits 4-0 = day
    let dos_year = (year.max(1980) - 1980).min(127) as u16;
    let dos_date = (dos_year << 9) | ((month as u16) << 5) | (day as u16);

    // DOS time: bits 15-11 = hour, bits 10-5 = minute, bits 4-0 = second/2
    let dos_time = (hour << 11) | (minute << 5) | second;

    (dos_time, dos_date)
}

fn days_to_ymd(days_since_epoch: i64) -> (i32, i32, i32) {
    // Algorithm from Howard Hinnant's date library (civil_from_days)
    let z = days_since_epoch + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64 + era * 400) as i32;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as i32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as i32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

/// Minimum of the value and 0xFFFFFFFF (for ZIP64 overflow markers).
pub fn zip64_overflow_u32(val: u64) -> u32 {
    if val >= 0xFFFFFFFF {
        0xFFFFFFFF
    } else {
        val as u32
    }
}

/// Minimum of the value and 0xFFFF (for ZIP64 overflow markers).
pub fn zip64_overflow_u16(val: u64) -> u16 {
    if val >= 0xFFFF {
        0xFFFF
    } else {
        val as u16
    }
}
