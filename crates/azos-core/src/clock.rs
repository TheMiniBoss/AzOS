//! The date and time of the bar.

use std::fmt;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Clock {
    /// 0 is Sunday, as Windows counts.
    pub weekday: u16,
    pub day: u16,
    /// From 1 to 12.
    pub month: u16,
    pub hour: u16,
    pub minute: u16,
}

impl fmt::Display for Clock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let day = DAYS[usize::from(self.weekday) % 7];
        let month = MONTHS[usize::from(self.month.max(1) - 1) % 12];
        write!(
            f,
            "{day} {} {month}  {:02}:{:02}",
            self.day, self.hour, self.minute
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn writes_the_date_and_time() {
        let clock = super::Clock {
            weekday: 5,
            day: 1,
            month: 1,
            hour: 9,
            minute: 5,
        };
        assert_eq!(clock.to_string(), "Fri 1 Jan  09:05");
    }
}
