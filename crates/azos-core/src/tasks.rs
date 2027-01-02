//! What runs on the computer, and what it takes.

use std::collections::HashMap;

/// A process of Windows at one moment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Process {
    pub id: u32,
    /// When it started, in the unit of Windows. Windows gives the number of an ended process to a new one: both
    /// together name one process for good.
    pub started: i64,
    /// Its program without its folder, such as `notepad.exe`.
    pub name: String,
    /// The path of its program; `None` when Windows does not say.
    pub program: Option<String>,
    /// The time the processor spent on it, in 100 ns, all cores together.
    pub busy: u64,
    /// What it alone holds, in bytes.
    pub memory: u64,
}

/// The whole computer at one moment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    /// In 100 ns, from any start.
    pub at: u64,
    pub cores: u32,
    /// Without the one that stands for the rest of the processor.
    pub processes: Vec<Process>,
    /// The time the processor did nothing, in 100 ns, all cores together.
    pub idle: u64,
    pub memory: u64,
    pub memory_free: u64,
    /// The bytes of the network since the start of Windows.
    pub received: u64,
    pub sent: u64,
}

/// What the computer does between two readings.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Load {
    /// From 0 to 100.
    pub processor: f32,
    /// From 0 to 100.
    pub memory: f32,
    /// Bytes per second.
    pub received: u64,
    pub sent: u64,
}

/// The processes of one program.
#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    /// Stays the same from a reading to the next.
    pub key: String,
    /// The name of the program for Windows, until the app gives a better one.
    pub name: String,
    pub program: Option<String>,
    /// Their numbers and their starts.
    pub processes: Vec<(u32, i64)>,
    /// From 0 to 100, for all the cores.
    pub processor: f32,
    pub memory: u64,
}

/// The part of `of` that `part` takes, from 0 to 100.
fn percent(part: u64, of: u64) -> f32 {
    if of == 0 {
        0.0
    } else {
        (part as f64 * 100.0 / of as f64).min(100.0) as f32
    }
}

fn time(before: &Reading, now: &Reading) -> u64 {
    now.at.saturating_sub(before.at) * u64::from(now.cores.max(1))
}

pub fn load(before: &Reading, now: &Reading) -> Load {
    let time = time(before, now);
    let passed = u128::from(now.at.saturating_sub(before.at).max(1));
    // An adapter that leaves takes its bytes with it.
    let per_second =
        |before: u64, after: u64| (u128::from(after.saturating_sub(before)) * 10_000_000 / passed) as u64;
    Load {
        processor: if time == 0 {
            0.0
        } else {
            100.0 - percent(now.idle.saturating_sub(before.idle), time)
        },
        memory: percent(now.memory.saturating_sub(now.memory_free), now.memory),
        received: per_second(before.received, now.received),
        sent: per_second(before.sent, now.sent),
    }
}

/// The processes by program, the biggest in memory first.
pub fn tasks(before: &Reading, now: &Reading) -> Vec<Task> {
    let time = time(before, now);
    let busy: HashMap<_, _> = before
        .processes
        .iter()
        .map(|p| ((p.id, p.started), p.busy))
        .collect();
    let mut places: HashMap<String, usize> = HashMap::new();
    let mut tasks: Vec<Task> = Vec::new();
    for process in &now.processes {
        let key = process.program.as_ref().unwrap_or(&process.name).to_lowercase();
        let place = *places.entry(key.clone()).or_insert_with(|| {
            tasks.push(Task {
                key,
                name: process.name.clone(),
                program: process.program.clone(),
                processes: Vec::new(),
                processor: 0.0,
                memory: 0,
            });
            tasks.len() - 1
        });
        let task = &mut tasks[place];
        let id = (process.id, process.started);
        // A process that was not there has all its time since.
        let since = process
            .busy
            .saturating_sub(busy.get(&id).copied().unwrap_or_default());
        task.processes.push(id);
        task.processor = (task.processor + percent(since, time)).min(100.0);
        task.memory += process.memory;
    }
    tasks.sort_by(|a, b| b.memory.cmp(&a.memory).then_with(|| a.key.cmp(&b.key)));
    tasks
}

/// `3.4%`, and `0%` for what does not count.
pub fn share(percent: f32) -> String {
    if percent < 0.05 {
        "0%".into()
    } else if percent < 9.95 {
        format!("{percent:.1}%")
    } else {
        format!("{percent:.0}%")
    }
}

/// `1.2 MB/s`.
pub fn speed(bytes: u64) -> String {
    format!("{}/s", crate::settings::bytes(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(id: u32, name: &str, busy: u64, memory: u64) -> Process {
        Process {
            id,
            started: 1,
            name: name.into(),
            program: Some(format!(r"C:\{name}")),
            busy,
            memory,
        }
    }

    fn reading(at: u64, idle: u64, processes: Vec<Process>) -> Reading {
        Reading {
            at,
            cores: 2,
            processes,
            idle,
            memory: 1000,
            memory_free: 250,
            received: at,
            sent: 0,
        }
    }

    #[test]
    fn groups_the_processes_of_a_program() {
        let before = reading(
            0,
            0,
            vec![process(1, "a.exe", 100, 5), process(2, "b.exe", 0, 50)],
        );
        let now = reading(
            1000,
            1500,
            vec![
                process(1, "a.exe", 300, 5),
                process(2, "b.exe", 0, 50),
                process(3, "A.exe", 100, 6),
            ],
        );
        let tasks = tasks(&before, &now);
        assert_eq!(tasks[0].name, "b.exe");
        assert_eq!(tasks[1].processes, [(1, 1), (3, 1)]);
        assert_eq!((tasks[1].processor, tasks[1].memory), (15.0, 11));
    }

    #[test]
    fn a_number_given_again_is_another_process() {
        let before = reading(0, 0, vec![process(1, "a.exe", 900, 0)]);
        let new = Process {
            started: 2,
            ..process(1, "a.exe", 200, 0)
        };
        assert_eq!(tasks(&before, &reading(1000, 0, vec![new]))[0].processor, 10.0);
    }

    #[test]
    fn measures_the_computer() {
        let second = 10_000_000;
        let load = load(&reading(0, 0, Vec::new()), &reading(second, second, Vec::new()));
        assert_eq!((load.processor, load.memory), (50.0, 75.0));
        assert_eq!((load.received, load.sent), (second, 0));
    }

    #[test]
    fn the_same_moment_divides_by_nothing() {
        let same = reading(5, 5, vec![process(1, "a.exe", 9, 0)]);
        assert_eq!(load(&same, &same).processor, 0.0);
        assert_eq!(tasks(&same, &same)[0].processor, 0.0);
    }

    #[test]
    fn writes_the_shares() {
        assert_eq!([0.01, 3.44, 9.97, 56.7].map(share), ["0%", "3.4%", "10%", "57%"]);
    }
}
