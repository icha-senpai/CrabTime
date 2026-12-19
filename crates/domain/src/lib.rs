pub mod blog;
pub mod lab;

pub const COUNTER_ID: u8 = 0;
pub const MAX_NOTE_CHARS: usize = 160;

pub fn note_text(text: &str) -> Result<&str, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Err("A note cannot be empty");
    }
    if text.chars().count() > MAX_NOTE_CHARS {
        return Err("A note can contain at most 160 characters");
    }
    if text.chars().any(char::is_control) {
        return Err("A note must be a single line of text");
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_trimmed_single_line_by_characters() {
        assert_eq!(note_text("  hello  "), Ok("hello"));
        assert!(note_text(" \n ").is_err());
        assert!(note_text("one\ntwo").is_err());
        assert!(note_text(&"🦀".repeat(MAX_NOTE_CHARS)).is_ok());
        assert!(note_text(&"🦀".repeat(MAX_NOTE_CHARS + 1)).is_err());
    }
}
