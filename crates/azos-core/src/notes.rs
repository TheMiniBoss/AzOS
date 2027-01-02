//! The texts of Notes: how a file writes them.

/// The largest file to open, in bytes: with more, each key takes too long.
pub const MOST: u64 = 1 << 20;

/// How a file writes the letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Coding {
    #[default]
    Utf8,
    /// With a mark at the start.
    Utf8Marked,
    Utf16Little,
    Utf16Big,
    /// What Windows wrote in the West before Unicode.
    Windows1252,
}

/// How a file ends its lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ending {
    #[default]
    Windows,
    Unix,
    OldMac,
}

/// How a file writes its text. In memory, a line ends with `\n` alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Format {
    pub coding: Coding,
    pub ending: Ending,
}

const CODINGS: [(Coding, &str); 5] = [
    (Coding::Utf8, "UTF-8"),
    (Coding::Utf8Marked, "UTF-8 with BOM"),
    (Coding::Utf16Little, "UTF-16 LE"),
    (Coding::Utf16Big, "UTF-16 BE"),
    (Coding::Windows1252, "Windows-1252"),
];

const ENDINGS: [(Ending, &str, &str); 3] = [
    (Ending::Windows, "CRLF", "\r\n"),
    (Ending::Unix, "LF", "\n"),
    (Ending::OldMac, "CR", "\r"),
];

/// The letters of Windows-1252 from 0x80 to 0x9F. The others are those of Unicode.
const WESTERN: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}',
    '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

impl Format {
    /// Such as "UTF-8, CRLF".
    pub fn name(&self) -> String {
        let coding = CODINGS.iter().find(|c| c.0 == self.coding).map_or("", |c| c.1);
        let ending = ENDINGS.iter().find(|e| e.0 == self.ending).map_or("", |e| e.1);
        format!("{coding}, {ending}")
    }

    pub fn from_name(name: &str) -> Option<Format> {
        let (coding, ending) = name.split_once(", ")?;
        Some(Format {
            coding: CODINGS.iter().find(|c| c.1 == coding)?.0,
            ending: ENDINGS.iter().find(|e| e.1 == ending)?.0,
        })
    }
}

/// The text of a file, or `None` when it is not one.
pub fn read(bytes: &[u8]) -> Option<(String, Format)> {
    let wide = |bytes: &[u8], unit: fn([u8; 2]) -> u16| {
        if bytes.len() % 2 == 1 {
            return None;
        }
        let units: Vec<u16> = bytes.chunks_exact(2).map(|b| unit([b[0], b[1]])).collect();
        String::from_utf16(&units).ok()
    };
    let (text, coding) = match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => (String::from_utf8(rest.to_vec()).ok()?, Coding::Utf8Marked),
        [0xFF, 0xFE, rest @ ..] => (wide(rest, u16::from_le_bytes)?, Coding::Utf16Little),
        [0xFE, 0xFF, rest @ ..] => (wide(rest, u16::from_be_bytes)?, Coding::Utf16Big),
        _ if bytes.contains(&0) => return None,
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => (text.into(), Coding::Utf8),
            Err(_) => (bytes.iter().map(|&b| western(b)).collect(), Coding::Windows1252),
        },
    };
    let windows = text.matches("\r\n").count();
    let unix = text.matches('\n').count() - windows;
    let old = text.matches('\r').count() - windows;
    let ending = if windows + unix + old == 0 || (windows >= unix && windows >= old) {
        Ending::Windows
    } else if unix >= old {
        Ending::Unix
    } else {
        Ending::OldMac
    };
    Some((plain(&text), Format { coding, ending }))
}

/// With `\n` alone at the end of the lines.
pub fn plain(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn western(byte: u8) -> char {
    match byte {
        0x80..=0x9F => WESTERN[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

/// The bytes of a file with this text, or `None` when `format` lacks one of its letters.
pub fn write(text: &str, format: Format) -> Option<Vec<u8>> {
    let end = ENDINGS
        .iter()
        .find(|e| e.0 == format.ending)
        .map_or("\n", |e| e.2);
    let text = text.replace('\n', end);
    let wide = |mark: [u8; 2], bytes: fn(u16) -> [u8; 2]| {
        mark.into_iter()
            .chain(text.encode_utf16().flat_map(bytes))
            .collect()
    };
    Some(match format.coding {
        Coding::Utf8 => text.into_bytes(),
        Coding::Utf8Marked => [b"\xEF\xBB\xBF", text.as_bytes()].concat(),
        Coding::Utf16Little => wide([0xFF, 0xFE], u16::to_le_bytes),
        Coding::Utf16Big => wide([0xFE, 0xFF], u16::to_be_bytes),
        Coding::Windows1252 => text
            .chars()
            .map(|c| match WESTERN.iter().position(|&w| w == c) {
                Some(at) => u8::try_from(at + 0x80).ok(),
                None => u8::try_from(c).ok().filter(|b| !(0x80..=0x9F).contains(b)),
            })
            .collect::<Option<_>>()?,
    })
}

/// The first line that says something, for the name of a text without a file.
pub fn title(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(line.chars().take(30).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_written_as_it_was_read() {
        let files: [(&[u8], &str, &str); 8] = [
            (b"", "", "UTF-8, CRLF"),
            (b"a\r\nb", "a\nb", "UTF-8, CRLF"),
            ("é\n\n".as_bytes(), "é\n\n", "UTF-8, LF"),
            (b"a\rb", "a\nb", "UTF-8, CR"),
            (b"\xEF\xBB\xBFa\n", "a\n", "UTF-8 with BOM, LF"),
            (b"\xFF\xFEa\0\r\0\n\0", "a\n", "UTF-16 LE, CRLF"),
            (b"\xFE\xFF\0a", "a", "UTF-16 BE, CRLF"),
            (b"\x80 caf\xE9 \x81", "€ café \u{81}", "Windows-1252, CRLF"),
        ];
        for (bytes, text, name) in files {
            let (read, format) = read(bytes).unwrap();
            assert_eq!((read.as_str(), format.name().as_str()), (text, name));
            assert_eq!(Format::from_name(name), Some(format));
            assert_eq!(write(text, format).as_deref(), Some(bytes));
        }
    }

    #[test]
    fn what_is_not_text_is_refused() {
        assert_eq!(read(b"MZ\0\x01"), None);
        assert_eq!(read(b"\xFF\xFEa"), None);
        // Half of a letter.
        assert_eq!(read(b"\xFF\xFE\x00\xD8"), None);
        assert_eq!(read(b"\xEF\xBB\xBF\xFF"), None);
    }

    #[test]
    fn a_letter_that_the_format_lacks() {
        let western = Format {
            coding: Coding::Windows1252,
            ending: Ending::Unix,
        };
        assert_eq!(write("œuf", western).as_deref(), Some(&b"\x9Cuf"[..]));
        assert_eq!(write("日", western), None);
        assert_eq!(write("\u{80}", western), None);
    }

    #[test]
    fn mixed_lines_take_the_most_common_end() {
        let (text, format) = read(b"a\nb\r\nc\n").unwrap();
        assert_eq!((text.as_str(), format.ending), ("a\nb\nc\n", Ending::Unix));
    }

    #[test]
    fn names_a_text_without_a_file() {
        assert_eq!(title("\n  hello there  \nmore"), Some("hello there".into()));
        assert_eq!(title(" \n"), None);
    }
}
