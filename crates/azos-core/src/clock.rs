//! The date and time of the bar.

use std::fmt;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Clock {
    /// 0 is Sunday, as Windows counts.
    pub weekday: u16,
    pub day: u16,
    /// From 1 to 12.
    pub month: u16,
    pub year: u16,
    pub hour: u16,
    pub minute: u16,
}

const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

impl Clock {
    fn words(&self) -> (&'static str, &'static str) {
        let day = DAYS[usize::from(self.weekday) % 7];
        (day, MONTHS[usize::from(self.month.max(1) - 1) % 12])
    }

    /// `09:05`.
    pub fn time(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    /// `Fri 1 Jan`.
    pub fn day(&self) -> String {
        let (day, month) = self.words();
        format!("{} {} {}", &day[..3], self.day, &month[..3])
    }

    /// `Friday 1 January`.
    pub fn date(&self) -> String {
        let (day, month) = self.words();
        format!("{day} {} {month}", self.day)
    }
}

/// `Fri 1 Jan  09:05`.
impl fmt::Display for Clock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}  {}", self.day(), self.time())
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
            year: 2027,
            hour: 9,
            minute: 5,
        };
        assert_eq!(clock.to_string(), "Fri 1 Jan  09:05");
        assert_eq!(clock.date(), "Friday 1 January");
    }
}
