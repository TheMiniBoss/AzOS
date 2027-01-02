//! What the apps tell: a message, a download that ended.

use crate::clock::Clock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The one of Windows.
    pub id: u32,
    /// The identity of the app, and its name.
    pub app: String,
    pub name: String,
    pub title: String,
    /// Empty when the title says it all.
    pub text: String,
    pub at: Clock,
}

impl Note {
    /// `lines` are the texts of the app, the title first.
    pub fn new(id: u32, (app, name): (String, String), lines: Vec<String>, at: Clock) -> Note {
        let mut lines = lines
            .iter()
            .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|l| !l.is_empty());
        Note {
            id,
            app,
            title: lines.next().unwrap_or_else(|| "New notification".into()),
            text: lines.collect::<Vec<_>>().join(" "),
            name,
            at,
        }
    }

    /// The time, or the day when it is another one.
    pub fn when(&self, now: &Clock) -> String {
        if (self.at.day, self.at.month, self.at.year) == (now.day, now.month, now.year) {
            self.at.time()
        } else {
            self.at.day()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Remove(u32),
    Clear,
    /// That Windows lets us read them.
    Access,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_the_texts_in_lines_and_says_when() {
        let at = Clock {
            weekday: 6,
            day: 2,
            month: 1,
            year: 2027,
            hour: 9,
            minute: 5,
        };
        let of = || ("app".to_string(), "App".to_string());
        let lines = [" ", "Hello\r\nyou", "one", "", "two"].map(String::from).to_vec();
        let note = Note::new(1, of(), lines, at);
        assert_eq!((&*note.title, &*note.text), ("Hello you", "one two"));
        assert_eq!(note.when(&Clock { hour: 23, ..at }), "09:05");
        assert_eq!(note.when(&Clock { day: 3, ..at }), "Sat 2 Jan");
        assert_eq!(Note::new(1, of(), vec![], at).title, "New notification");
    }
}
