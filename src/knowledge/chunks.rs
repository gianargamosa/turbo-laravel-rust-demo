/// The most characters a chunk has, unless one word is longer: about 300 tokens, small enough
/// that a match is about one thing, and large enough to answer from.
const MAX: usize = 1200;

/// Paragraphs up to this long are repeated at the start of the next chunk, so a chunk that begins
/// mid-topic keeps the lines that led up to it.
const OVERLAP: usize = 300;

/// Split `text` into chunks of whole paragraphs, splitting paragraphs that are too long at
/// sentences, then words.
pub fn split(text: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let length = |parts: &[String]| parts.iter().map(|part| part.len() + 2).sum::<usize>();

    for piece in paragraphs(text).flat_map(|paragraph| fit(&paragraph)) {
        if !current.is_empty() && length(&current) + piece.len() > MAX {
            let carried = current
                .last()
                .filter(|last| last.len() <= OVERLAP && last.len() + piece.len() < MAX)
                .cloned();
            chunks.push(current.join("\n\n"));
            current = carried.into_iter().collect();
        }

        current.push(piece);
    }

    if !current.is_empty() {
        chunks.push(current.join("\n\n"));
    }

    chunks
}

/// Blocks of text separated by blank lines, with the spaces in each line collapsed.
fn paragraphs(text: &str) -> impl Iterator<Item = String> {
    let text = text.replace("\r\n", "\n");
    let blocks: Vec<String> = text
        .split("\n\n")
        .map(|block| {
            block
                .lines()
                .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .filter(|block| !block.is_empty())
        .collect();

    blocks.into_iter()
}

/// A paragraph in pieces of at most [`MAX`] characters.
fn fit(paragraph: &str) -> Vec<String> {
    if paragraph.len() <= MAX {
        return vec![paragraph.to_owned()];
    }

    let mut pieces = Vec::new();
    let mut piece = String::new();

    for word in sentences(paragraph).flat_map(|sentence| sentence_or_words(sentence)) {
        if !piece.is_empty() && piece.len() + 1 + word.len() > MAX {
            pieces.push(std::mem::take(&mut piece));
        }
        if !piece.is_empty() {
            piece.push(' ');
        }
        piece.push_str(word);
    }

    if !piece.is_empty() {
        pieces.push(piece);
    }

    pieces
}

fn sentences(paragraph: &str) -> impl Iterator<Item = &str> {
    paragraph
        .split_inclusive(['.', '!', '?'])
        .map(str::trim)
        .filter(|sentence| !sentence.is_empty())
}

/// A sentence whole when it fits, and otherwise its words.
fn sentence_or_words(sentence: &str) -> Vec<&str> {
    match sentence.len() <= MAX {
        true => vec![sentence],
        false => sentence.split_whitespace().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX, split};

    #[test]
    fn short_text_is_one_chunk() {
        assert_eq!(
            split("  Refunds take   five days.\r\n\r\n\n Shipping is free. "),
            ["Refunds take five days.\n\nShipping is free."]
        );
        assert!(split(" \n\n ").is_empty());
    }

    #[test]
    fn paragraphs_fill_chunks_and_short_ones_carry_over() {
        let long = "word ".repeat(150).trim().to_owned(); // 749 characters
        let text = format!("{long}\n\nA short heading\n\n{long}");

        let chunks = split(&text);

        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0], format!("{long}\n\nA short heading"));
        assert_eq!(chunks[1], format!("A short heading\n\n{long}"));
    }

    #[test]
    fn long_paragraphs_split_at_sentences_then_words() {
        let sentence = format!("{}.", "word ".repeat(100).trim());
        let paragraph = vec![sentence.clone(); 5].join(" ");
        let run_on = "x".repeat(10) + &" y".repeat(2000);

        let chunks = split(&paragraph);
        let words = split(&run_on);

        assert!(chunks.iter().all(|chunk| chunk.len() <= MAX && chunk.ends_with('.')));
        assert_eq!(chunks.join(" "), paragraph);
        assert!(words.len() > 1 && words.iter().all(|chunk| chunk.len() <= MAX));
    }
}
