#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkdownBlock {
    Heading(String),
    Bullet(String),
    Paragraph(String),
}

/// Lightweight Markdown preview parser used by the COSMIC task drawer.
/// It handles ATX headings, unordered/numbered list items, and paragraphs,
/// and strips common inline emphasis/code markers for display.
pub fn parse_markdown(input: &str) -> Vec<MarkdownBlock> {
    let mut blocks = Vec::new();
    for raw_line in input.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(text) = line.strip_prefix('#') {
            let text = text.trim_start_matches('#').trim();
            if !text.is_empty() {
                blocks.push(MarkdownBlock::Heading(clean_inline(text)));
            }
            continue;
        }
        if let Some(text) = line
            .strip_prefix("- ")
            .or_else(|| line.strip_prefix("* "))
            .or_else(|| line.strip_prefix("+ "))
        {
            blocks.push(MarkdownBlock::Bullet(clean_inline(text.trim())));
            continue;
        }
        if let Some((prefix, text)) = split_ordered_list(line) {
            let _ = prefix;
            blocks.push(MarkdownBlock::Bullet(clean_inline(text.trim())));
            continue;
        }
        blocks.push(MarkdownBlock::Paragraph(clean_inline(line)));
    }
    blocks
}

fn split_ordered_list(line: &str) -> Option<(&str, &str)> {
    let digits_len = line.chars().take_while(|ch| ch.is_ascii_digit()).count();
    if digits_len == 0 {
        return None;
    }
    let rest = &line[digits_len..];
    let rest = rest.strip_prefix(". ")?;
    Some((&line[..digits_len + 2], rest))
}

fn clean_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '*' | '_' | '`' => {}
            '[' => {
                // [label](url) -> label
                let mut label = String::new();
                let mut closed = false;
                for next in chars.by_ref() {
                    if next == ']' {
                        closed = true;
                        break;
                    }
                    label.push(next);
                }
                if closed && chars.peek() == Some(&'(') {
                    chars.next();
                    for next in chars.by_ref() {
                        if next == ')' {
                            break;
                        }
                    }
                    out.push_str(&label);
                } else if closed {
                    out.push('[');
                    out.push_str(&label);
                    out.push(']');
                } else {
                    out.push('[');
                    out.push_str(&label);
                }
            }
            other => out.push(other),
        }
    }
    out.trim().to_string()
}
