use cosmic_planify_core::markdown::{MarkdownBlock, parse_markdown};

#[test]
fn parses_headings_lists_paragraphs_and_inline_markers() {
    let blocks = parse_markdown(
        "# Heading\n\n- one\n- two\n1. three\n\n**bold** and `code` and [link](https://example.com)\n",
    );
    assert_eq!(
        blocks,
        vec![
            MarkdownBlock::Heading("Heading".into()),
            MarkdownBlock::Bullet("one".into()),
            MarkdownBlock::Bullet("two".into()),
            MarkdownBlock::Bullet("three".into()),
            MarkdownBlock::Paragraph("bold and code and link".into()),
        ]
    );
}

#[test]
fn empty_markdown_has_no_blocks() {
    assert!(parse_markdown("").is_empty());
    assert!(parse_markdown("\n\n").is_empty());
}
