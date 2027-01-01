//! When the rescue program starts AzOS again, and when it gives the desktop of Windows back.

use std::time::Duration;

/// The patience of the rescue program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The time AzOS has to say that it is on screen.
    pub ready: Duration,
    /// The longest time between two signs of life.
    pub beat: Duration,
    /// Signs of life missed in a row before AzOS counts as frozen. More than one: a computer that wakes up
    /// has missed one through no fault of AzOS.
    pub missed_beats: u32,
    /// Failures within `window` before giving up.
    pub failures: usize,
    pub window: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            ready: Duration::from_secs(20),
            beat: Duration::from_secs(5),
            missed_beats: 2,
            failures: 3,
            window: Duration::from_secs(120),
        }
    }
}

/// How AzOS ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// It was asked to quit.
    Quit,
    /// It asked for the update that is ready.
    Update,
    /// The program could not be started at all.
    NotStarted,
    /// It never said it was on screen.
    NeverReady,
    Crashed(i32),
    Frozen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    StartAgain,
    /// Give the desktop of Windows back, and stop.
    Restore,
}

/// Remembers the failures.
#[derive(Debug, Clone)]
pub struct Policy {
    limits: Limits,
    failures: Vec<Duration>,
}

impl Policy {
    pub fn new(limits: Limits) -> Self {
        Policy {
            limits,
            failures: Vec::new(),
        }
    }

    /// AzOS ended `now` (the time since the rescue program started).
    pub fn next(&mut self, end: End, now: Duration) -> Next {
        match end {
            // Trying again would change nothing.
            End::Quit | End::NotStarted => return Next::Restore,
            End::Update => return Next::StartAgain,
            End::NeverReady | End::Crashed(_) | End::Frozen => {}
        }
        self.failures
            .retain(|&t| now.saturating_sub(t) <= self.limits.window);
        self.failures.push(now);
        if self.failures.len() >= self.limits.failures {
            Next::Restore
        } else {
            Next::StartAgain
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    #[test]
    fn gives_up_after_failures_close_together() {
        let mut policy = Policy::new(Limits::default());
        assert_eq!(policy.next(End::Crashed(1), at(5)), Next::StartAgain);
        assert_eq!(policy.next(End::NeverReady, at(30)), Next::StartAgain);
        assert_eq!(policy.next(End::Frozen, at(60)), Next::Restore);
    }

    #[test]
    fn forgets_old_failures() {
        let mut policy = Policy::new(Limits::default());
        for hour in 1..10 {
            assert_eq!(policy.next(End::Crashed(1), at(hour * 3600)), Next::StartAgain);
        }
    }

    #[test]
    fn an_update_is_not_a_failure() {
        let mut policy = Policy::new(Limits::default());
        for second in 0..5 {
            assert_eq!(policy.next(End::Update, at(second)), Next::StartAgain);
        }
    }

    #[test]
    fn does_not_insist_when_it_is_useless() {
        assert_eq!(
            Policy::new(Limits::default()).next(End::Quit, at(1)),
            Next::Restore
        );
        assert_eq!(
            Policy::new(Limits::default()).next(End::NotStarted, at(1)),
            Next::Restore
        );
    }
}
