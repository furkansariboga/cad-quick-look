//! Text helpers. Numbers never depend on the user's locale.

/// Non-empty lines, whatever the line ending is.
pub fn lines(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    data.split(|&b| b == b'\n' || b == b'\r').filter(|l| !l.is_empty())
}

pub fn words(line: &[u8]) -> impl Iterator<Item = &[u8]> {
    line.split(|b| b.is_ascii_whitespace() || *b == 0x0b).filter(|w| !w.is_empty())
}

pub fn number(word: &[u8]) -> Option<f64> {
    std::str::from_utf8(word).ok()?.parse().ok()
}

pub fn integer(word: &[u8]) -> Option<i64> {
    std::str::from_utf8(word).ok()?.parse().ok()
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A vertex number from a file. `u32::MAX` never is a valid one.
pub fn index(value: f64) -> u32 {
    if value >= 0.0 && value < f64::from(u32::MAX) {
        value as u32
    } else {
        u32::MAX
    }
}

pub fn find(data: &[u8], needle: &[u8]) -> Option<usize> {
    data.windows(needle.len()).position(|w| w == needle)
}
