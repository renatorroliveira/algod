//! Text from a container that a person will read.

/// Replaces invalid characters and removes control codes, which could rewrite
/// what a terminal shows.
pub fn clean(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn keeps_text_and_drops_control_codes() {
        assert_eq!(clean(b"a\x1b[31mb\r\n\tc\x00\xff"), "a[31mb\n\tc\u{fffd}");
    }
}
