//! Alarms, a timer and a stopwatch. Moments are in milliseconds, of a clock that goes on while AzOS is closed.

use crate::clock::Clock;

const DAY: i64 = 24 * 60;
const WEEK: i64 = 7 * DAY;
/// An alarm still rings this many minutes late, when the computer was asleep.
const LATE: i64 = 10;

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alarm {
    pub hour: u8,
    pub minute: u8,
    /// From Sunday. None: once, then it turns itself off.
    pub days: [bool; 7],
    pub on: bool,
    pub name: String,
}

impl Alarm {
    fn minute_of_day(&self) -> i64 {
        i64::from(self.hour) * 60 + i64::from(self.minute)
    }

    pub fn repeats(&self) -> bool {
        self.days.contains(&true)
    }

    fn rings_at(&self, minute: i64) -> bool {
        let minute = minute.rem_euclid(WEEK);
        let day = (minute / DAY) as usize;
        minute % DAY == self.minute_of_day() && (!self.repeats() || self.days[day])
    }

    /// Whether it rings after the time that was read before, up to now.
    pub fn rings(&self, before: &Clock, now: &Clock) -> bool {
        let passed = (of_week(now) - of_week(before)).rem_euclid(WEEK).min(LATE);
        self.on && (0..passed).any(|ago| self.rings_at(of_week(now) - ago))
    }

    /// The minutes before it rings.
    fn wait(&self, now: &Clock) -> Option<i64> {
        let now = of_week(now);
        // The first day again: the time may have passed today.
        (1..=WEEK).find(|wait| self.on && self.rings_at(now + wait))
    }

    /// `Rings in 7 h 30 min`.
    pub fn says(&self, now: &Clock) -> String {
        match self.wait(now).map(|w| (w / DAY, w % DAY / 60, w % 60)) {
            None => "Off".into(),
            Some((0, 0, minutes)) => format!("Rings in {minutes} min"),
            Some((0, hours, 0)) => format!("Rings in {hours} h"),
            Some((0, hours, minutes)) => format!("Rings in {hours} h {minutes} min"),
            Some((days, 0, _)) => format!("Rings in {days} d"),
            Some((days, hours, _)) => format!("Rings in {days} d {hours} h"),
        }
    }

    /// `Mon, Tue`.
    pub fn when(&self) -> String {
        match self.days {
            [false, false, false, false, false, false, false] => "Once".into(),
            [true, true, true, true, true, true, true] => "Every day".into(),
            [false, true, true, true, true, true, false] => "Weekdays".into(),
            [true, false, false, false, false, false, true] => "Weekend".into(),
            days => {
                let named = DAYS.iter().zip(days).filter(|(_, on)| *on).map(|(name, _)| *name);
                named.collect::<Vec<_>>().join(", ")
            }
        }
    }

    pub fn time(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    /// For a file.
    pub fn write(&self) -> [String; 4] {
        let days = self.days.map(|on| if on { '1' } else { '0' });
        [
            self.time(),
            days.iter().collect(),
            if self.on { "1" } else { "0" }.into(),
            self.name.clone(),
        ]
    }

    pub fn read(kept: &[String]) -> Option<Alarm> {
        let [time, days, on, name] = kept else {
            return None;
        };
        let (hour, minute) = time.split_once(':')?;
        let (hour, minute) = (hour.parse().ok()?, minute.parse().ok()?);
        let days: Vec<bool> = days.chars().map(|c| c == '1').collect();
        (hour < 24 && minute < 60).then_some(Alarm {
            hour,
            minute,
            days: days.try_into().ok()?,
            on: on == "1",
            name: name.clone(),
        })
    }
}

fn of_week(now: &Clock) -> i64 {
    i64::from(now.weekday) * DAY + i64::from(now.hour) * 60 + i64::from(now.minute)
}

/// Counts up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stopwatch {
    /// When it began or went on.
    pub since: Option<u64>,
    /// What it had counted before.
    pub before: u64,
    /// The whole time at each lap.
    pub laps: Vec<u64>,
}

impl Stopwatch {
    pub fn counted(&self, now: u64) -> u64 {
        self.before + self.since.map_or(0, |since| now.saturating_sub(since))
    }

    /// Starts, stops, or goes on.
    pub fn toggle(&mut self, now: u64) {
        self.before = self.counted(now);
        self.since = match self.since {
            Some(_) => None,
            None => Some(now),
        };
    }

    pub fn lap(&mut self, now: u64) {
        self.laps.push(self.counted(now));
    }
}

/// Counts down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timer {
    /// What it counts from.
    pub whole: u64,
    /// When it ends, while it runs.
    pub ends: Option<u64>,
    /// What is left, while it waits.
    pub left: u64,
}

impl Timer {
    pub fn new(whole: u64) -> Timer {
        Timer {
            whole,
            ends: None,
            left: whole,
        }
    }

    pub fn left(&self, now: u64) -> u64 {
        self.ends.map_or(self.left, |ends| ends.saturating_sub(now))
    }

    /// Starts, stops, or goes on.
    pub fn toggle(&mut self, now: u64) {
        match self.ends {
            Some(_) => {
                self.left = self.left(now);
                self.ends = None;
            }
            None => self.ends = Some(now + self.left),
        }
    }

    /// Whether it has just ended: it is then ready to begin again.
    pub fn ended(&mut self, now: u64) -> bool {
        let ended = self.ends.is_some_and(|ends| ends <= now);
        if ended {
            *self = Timer::new(self.whole);
        }
        ended
    }
}

/// `4:05`, or `1:04:05`. What is left counts a second that has begun.
pub fn countdown(left: u64) -> String {
    clock(left.div_ceil(1000))
}

/// `4:05.3`.
pub fn counted(time: u64) -> String {
    format!("{}.{}", clock(time / 1000), time / 100 % 10)
}

fn clock(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(weekday: u16, hour: u16, minute: u16) -> Clock {
        Clock {
            weekday,
            hour,
            minute,
            ..Default::default()
        }
    }

    fn alarm(days: [bool; 7]) -> Alarm {
        Alarm {
            hour: 7,
            minute: 30,
            days,
            on: true,
            name: "School, 1st".into(),
        }
    }

    const ONCE: [bool; 7] = [false; 7];
    const MONDAY: [bool; 7] = [false, true, false, false, false, false, false];

    #[test]
    fn rings_once_at_its_time() {
        let alarm = alarm(ONCE);
        assert!(alarm.rings(&at(3, 7, 29), &at(3, 7, 30)));
        assert!(!alarm.rings(&at(3, 7, 30), &at(3, 7, 30)), "the same minute");
        assert!(!alarm.rings(&at(3, 7, 30), &at(3, 7, 31)));
        assert!(alarm.rings(&at(3, 2, 0), &at(3, 7, 35)), "a bit late");
        assert!(!alarm.rings(&at(3, 2, 0), &at(3, 9, 0)), "too late");
        let off = Alarm { on: false, ..alarm };
        assert!(!off.rings(&at(3, 7, 29), &at(3, 7, 30)));
    }

    #[test]
    fn rings_on_its_days() {
        let alarm = alarm(MONDAY);
        assert!(alarm.rings(&at(1, 7, 29), &at(1, 7, 30)));
        assert!(!alarm.rings(&at(2, 7, 29), &at(2, 7, 30)));
        // From Saturday to Sunday, the week begins again.
        let midnight = Alarm {
            hour: 0,
            minute: 0,
            days: [true, false, false, false, false, false, false],
            ..alarm
        };
        assert!(midnight.rings(&at(6, 23, 59), &at(0, 0, 0)));
    }

    #[test]
    fn says_when() {
        assert_eq!(alarm(ONCE).says(&at(3, 0, 0)), "Rings in 7 h 30 min");
        assert_eq!(alarm(ONCE).says(&at(3, 7, 30)), "Rings in 1 d");
        assert_eq!(alarm(ONCE).says(&at(3, 7, 29)), "Rings in 1 min");
        assert_eq!(alarm(MONDAY).says(&at(1, 8, 0)), "Rings in 6 d 23 h");
        assert_eq!(alarm(MONDAY).when(), "Mon");
        assert_eq!(alarm(ONCE).when(), "Once");
    }

    #[test]
    fn comes_back_from_a_file() {
        let alarm = alarm(MONDAY);
        assert_eq!(Alarm::read(&alarm.write()), Some(alarm.clone()));
        let mut wrong = alarm.write();
        wrong[0] = "25:00".into();
        assert_eq!(Alarm::read(&wrong), None);
    }

    #[test]
    fn counts_up_and_down() {
        let mut watch = Stopwatch::default();
        watch.toggle(1000);
        watch.toggle(3500);
        assert_eq!(watch.counted(9000), 2500);
        watch.toggle(10_000);
        assert_eq!(counted(watch.counted(70_040)), "1:02.5");

        let mut timer = Timer::new(60_000);
        timer.toggle(0);
        assert_eq!(countdown(timer.left(100)), "1:00");
        timer.toggle(20_000);
        assert_eq!(timer.left(90_000), 40_000);
        timer.toggle(100_000);
        assert!(!timer.ended(139_999));
        assert!(timer.ended(140_000));
        assert_eq!(timer, Timer::new(60_000));
        assert_eq!(countdown(3_600_000 + 61_000), "1:01:01");
    }
}
