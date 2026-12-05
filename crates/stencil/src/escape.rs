const LO: u64 = 0x0101_0101_0101_0101;
const HI: u64 = 0x8080_8080_8080_8080;

#[inline]
const fn has_byte(word: u64, byte: u8) -> bool {
    let v = word ^ (LO * byte as u64);
    (v.wrapping_sub(LO) & !v & HI) != 0
}

#[inline]
const fn needs_escape(word: u64) -> bool {
    has_byte(word, b'&') | has_byte(word, b'<') | has_byte(word, b'>') | has_byte(word, b'"') | has_byte(word, b'\'')
}

/// Appends `text` to `out`, escaped for HTML text and quoted attributes.
pub(crate) fn escape_into(out: &mut String, text: &str) {
    let bytes = text.as_bytes();
    let mut start = 0;
    let mut i = 0;

    while i < bytes.len() {
        // Most text has nothing to escape, so skip it eight bytes at a time.
        while let Some(chunk) = bytes.get(i..i + 8) {
            let word = u64::from_le_bytes(chunk.try_into().unwrap_or_default());
            if needs_escape(word) {
                break;
            }
            i += 8;
        }

        let stop = (i + 8).min(bytes.len());
        while i < stop {
            let replacement = match bytes[i] {
                b'&' => "&amp;",
                b'<' => "&lt;",
                b'>' => "&gt;",
                b'"' => "&quot;",
                b'\'' => "&#039;",
                _ => {
                    i += 1;
                    continue;
                }
            };
            out.push_str(&text[start..i]);
            out.push_str(replacement);
            i += 1;
            start = i;
        }
    }

    out.push_str(&text[start..]);
}

#[cfg(test)]
mod tests {
    use super::escape_into;

    fn escape(text: &str) -> String {
        let mut out = String::new();
        escape_into(&mut out, text);
        out
    }

    #[test]
    fn escapes_every_special_character_anywhere_in_the_text() {
        assert_eq!(escape(""), "");
        assert_eq!(
            escape("plain text that is long enough"),
            "plain text that is long enough"
        );
        assert_eq!(
            escape("<a href=\"x\">Tom & 'Jerry'</a>"),
            "&lt;a href=&quot;x&quot;&gt;Tom &amp; &#039;Jerry&#039;&lt;/a&gt;"
        );
        assert_eq!(escape("12345678<"), "12345678&lt;");
        assert_eq!(escape("héllo wörld <ü>"), "héllo wörld &lt;ü&gt;");
    }
}
