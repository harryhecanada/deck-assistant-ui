use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy)]
pub struct LocalDateTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub weekday: u32, // 0 = Sunday .. 6 = Saturday
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl LocalDateTime {
    pub fn hh_mm(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    pub fn ss(&self) -> String {
        format!("{:02}", self.second)
    }

    pub fn date_label(&self) -> String {
        const WEEKDAYS: [&str; 7] = [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ];
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let wd = WEEKDAYS.get(self.weekday as usize).copied().unwrap_or("");
        let mo = MONTHS
            .get(self.month.saturating_sub(1) as usize)
            .copied()
            .unwrap_or("");
        format!("{wd}, {mo} {}, {}", self.day, self.year)
    }
}

#[cfg(unix)]
mod sys {
    use std::ffi::c_int;

    #[repr(C)]
    pub struct Tm {
        pub tm_sec: c_int,
        pub tm_min: c_int,
        pub tm_hour: c_int,
        pub tm_mday: c_int,
        pub tm_mon: c_int,
        pub tm_year: c_int,
        pub tm_wday: c_int,
        pub tm_yday: c_int,
        pub tm_isdst: c_int,
        pub tm_gmtoff: isize,
        pub tm_zone: *const i8,
    }

    extern "C" {
        pub fn localtime_r(timep: *const i64, result: *mut Tm) -> *mut Tm;
    }
}

pub fn local_now() -> LocalDateTime {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    #[cfg(unix)]
    {
        let mut tm = sys::Tm {
            tm_sec: 0,
            tm_min: 0,
            tm_hour: 0,
            tm_mday: 1,
            tm_mon: 0,
            tm_year: 70,
            tm_wday: 4,
            tm_yday: 0,
            tm_isdst: 0,
            tm_gmtoff: 0,
            tm_zone: std::ptr::null(),
        };
        let ptr = unsafe { sys::localtime_r(&secs, &mut tm) };
        if !ptr.is_null() {
            return LocalDateTime {
                year: tm.tm_year + 1900,
                month: (tm.tm_mon + 1).max(1) as u32,
                day: tm.tm_mday.max(1) as u32,
                weekday: tm.tm_wday.clamp(0, 6) as u32,
                hour: tm.tm_hour.clamp(0, 23) as u32,
                minute: tm.tm_min.clamp(0, 59) as u32,
                second: tm.tm_sec.clamp(0, 59) as u32,
            };
        }
    }

    let day_secs = secs.rem_euclid(86_400) as u32;
    LocalDateTime {
        year: 1970,
        month: 1,
        day: 1,
        weekday: 4,
        hour: day_secs / 3600,
        minute: (day_secs % 3600) / 60,
        second: day_secs % 60,
    }
}
