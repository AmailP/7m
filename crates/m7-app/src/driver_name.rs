//! The name a timed run is kept under, as it is shown and saved.

/// The longest name [characters]. Design choice, assumed: long enough for a first name or
/// a short nickname, short enough for the best lines and the lap list.
pub const NAME_MAX: usize = 12;

/// A name as it is shown and saved: one line (control characters such as newlines and
/// tabs removed), runs of spaces as one, no spaces at either end, at most `NAME_MAX`
/// characters (not bytes). Nothing left: no name.
pub fn clean_name(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut space = false;
    for c in s.chars() {
        if c.is_control() {
            continue;
        }
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        out.push(c);
    }
    let cut: String = out.chars().take(NAME_MAX).collect();
    let cut = cut.trim_end();
    (!cut.is_empty()).then(|| cut.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_name_is_one_line_of_at_most_twelve() {
        assert_eq!(
            clean_name("  Annabelle-Marie  ").as_deref(),
            Some("Annabelle-Ma")
        );
        assert_eq!(clean_name("An\nna\tB").as_deref(), Some("AnnaB"));
        assert_eq!(clean_name("a   b").as_deref(), Some("a b"));
        assert_eq!(
            clean_name("Zoë🙂ééééééééééé").map(|s| s.chars().count()),
            Some(12)
        );
        assert_eq!(clean_name(" \n "), None);
        assert_eq!(
            clean_name("\"Ann\"  O'Hara").as_deref(),
            Some("\"Ann\" O'Hara")
        );
        assert_eq!(clean_name("abcdefghijk lm").as_deref(), Some("abcdefghijk"));
    }
}
