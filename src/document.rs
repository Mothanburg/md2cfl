//! Markdown preprocessing, YAML frontmatter stripping, LaTeX math extraction,
//! and CommonMark/GFM parsing via `comrak`.

use crate::diagnostics::{ConversionReport, Issue, SourceSpan};
use comrak::{Arena, Options, format_html, nodes::NodeValue, parse_document};
use regex::Regex;
use scraper::Html;
use std::sync::LazyLock;

#[cfg(test)]
mod specs;

/// Extracted fenced code block or LaTeX math expression held outside HTML parsing.
pub struct Block {
    pub info: String,
    pub source: String,
    pub inline: bool,
    pub pos: SourceSpan,
}

/// Parsed Markdown document ready for Storage XHTML translation.
pub struct Document {
    pub html: Html,
    pub blocks: Vec<Block>,
    pub marker: String,
}

fn clean(input: &str, report: &mut ConversionReport) -> String {
    let mut line = 1;
    let mut column = 0;
    input
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .map(|c| {
            column += 1;
            match c {
                '\n' => {
                    line += 1;
                    column = 0;
                    c
                }
                '\t' | ' '..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'.. => c,
                _ => {
                    report.warn(
                        Issue::new(
                            "INVALID_XML_CHARACTER",
                            "replaced disallowed XML 1.0 character",
                        ),
                        SourceSpan::at(line, column),
                        None,
                    );
                    '\u{fffd}'
                }
            }
        })
        .collect()
}

/// Strip leading YAML frontmatter (`---\n...\n---`) when the interior parses as
/// a non-empty YAML mapping, preserving original line numbers via blank newlines.
///
/// Checking for a YAML mapping avoids misinterpreting CommonMark thematic breaks
/// or setext headings such as `---\nfoo\n---`.
fn strip_frontmatter(source: &str) -> String {
    let Some(rest) = source.strip_prefix("---\n") else {
        return source.to_owned();
    };
    let mut offset = 0;
    let mut close_end = None;
    for line in rest.split_inclusive('\n') {
        let trimmed = line.trim_end_matches('\n');
        if trimmed == "---" || trimmed == "..." {
            close_end = Some((offset, offset + line.len()));
            break;
        }
        offset += line.len();
    }
    let Some((yaml_end, block_end)) = close_end else {
        return source.to_owned();
    };
    let yaml_body = &rest[..yaml_end];
    if yaml_body.trim().is_empty() {
        return source.to_owned();
    }
    let Ok(mapping) = serde_yaml_ng::from_str::<serde_yaml_ng::Mapping>(yaml_body) else {
        return source.to_owned();
    };
    if mapping.is_empty() {
        return source.to_owned();
    }
    let consumed = 4 + block_end;
    let newlines = source[..consumed].matches('\n').count();
    let mut out = String::with_capacity(source.len());
    for _ in 0..newlines {
        out.push('\n');
    }
    out.push_str(&source[consumed..]);
    out
}

fn placeholder(marker: &str, blocks: &mut Vec<Block>, block: Block) -> String {
    let id = blocks.len();
    blocks.push(block);
    format!("<span {marker}=\"{id}\"></span>")
}

/// Find the first occurrence of `needle` in `haystack` that is not escaped by
/// an odd number of preceding backslashes (when `needle` itself starts with `\`).
fn find_unescaped(haystack: &str, needle: &str) -> Option<usize> {
    let mut search_from = 0;
    while let Some(rel) = haystack[search_from..].find(needle) {
        let pos = search_from + rel;
        let backslashes = haystack[..pos]
            .bytes()
            .rev()
            .take_while(|&b| b == b'\\')
            .count();
        if backslashes % 2 == 0 {
            return Some(pos);
        }
        search_from = pos + needle.len();
    }
    None
}

// Locate code before adding the delimiters Comrak doesn't recognize. Preserve newlines
// after the replacement token so subsequent source positions stay on the same lines.
fn extra_math(source: &str, opts: &Options, marker: &str, blocks: &mut Vec<Block>) -> String {
    static MATH_OPEN_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"\\(\(|\[)|\\begin\{((?:align|aligned|alignat|equation|gather|",
            r"gathered|multline|flalign|split|cases|[pbBvV]?matrix)\*?)\}"
        ))
        .expect("valid math opener regex")
    });

    if !source.contains('\\') {
        return source.into();
    }
    let arena = Arena::new();
    let root = parse_document(&arena, source, opts);
    let offsets: Vec<_> = std::iter::once(0)
        .chain(source.match_indices('\n').map(|(p, _)| p + 1))
        .collect();
    let mut opaque = Vec::new();
    for node in root.descendants() {
        let d = node.data.borrow();
        let p = d.sourcepos;
        let offset = |n: usize| {
            offsets
                .get(n.saturating_sub(1))
                .copied()
                .unwrap_or(source.len())
        };
        let end = offset(p.end.line) + p.end.column;
        if matches!(d.value, NodeValue::Link(_) | NodeValue::Image(_)) {
            // Keep link text eligible for math, but never reinterpret escaped
            // parentheses in a destination or title as formula delimiters.
            let start = node
                .last_child()
                .map_or(p.start, |child| child.data.borrow().sourcepos.end);
            opaque.push(offset(start.line) + start.column..end);
        } else if matches!(
            d.value,
            NodeValue::Code(_)
                | NodeValue::CodeBlock(_)
                | NodeValue::HtmlBlock(_)
                | NodeValue::HtmlInline(_)
                | NodeValue::Math(_)
        ) {
            opaque.push(offset(p.start.line) + p.start.column.saturating_sub(1)..end);
        }
    }
    // Footnotes may be moved to the end of the tree, out of source order.
    opaque.sort_unstable_by_key(|span| span.start);
    let mut result = String::new();
    let mut cursor = 0;
    let mut i = 0;
    for cap in MATH_OPEN_RE.captures_iter(source) {
        let m = cap.get(0).expect("regex match group 0 must exist");
        let start = m.start();
        if start < cursor
            || source[..start]
                .bytes()
                .rev()
                .take_while(|&c| c == b'\\')
                .count()
                % 2
                == 1
        {
            continue;
        }
        while i < opaque.len() && opaque[i].end <= start {
            i += 1;
        }
        if i < opaque.len() && opaque[i].contains(&start) {
            continue;
        }
        // Scan only opening delimiters in the outer loop. A stray opener
        // in a code span must not consume the following real expression.
        let inline = cap.get(1).is_some_and(|v| v.as_str() == "(");
        let close = match cap.get(2) {
            Some(env) => format!("\\end{{{}}}", env.as_str()),
            None if inline => r"\)".into(),
            None => r"\]".into(),
        };
        let boundary = opaque.get(i).map_or(source.len(), |range| range.start);
        let Some(n) = source
            .get(m.end()..boundary)
            .and_then(|s| find_unescaped(s, &close))
        else {
            continue;
        };
        let end = m.end() + n + close.len();
        let body = if cap.get(2).is_some() {
            &source[start..end]
        } else {
            &source[m.end()..m.end() + n]
        };
        let line = offsets.partition_point(|p| *p <= start);
        let col = source[offsets[line - 1]..start].chars().count() + 1;
        let pos = SourceSpan::at(line, col);
        // A multiline expression inside a quote includes Markdown's prefix
        // on every continuation line. Strip exactly that many quote markers,
        // leaving any mathematical greater-than sign after them intact.
        let prefix = &source[offsets[line - 1]..start];
        let depth = prefix
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t' | '>'))
            .filter(|c| *c == '>')
            .count();
        let mut lines = body.split('\n');
        let mut formula = String::from(lines.next().unwrap_or_default());
        for mut continuation in lines {
            for _ in 0..depth {
                let Some(rest) = continuation.trim_start().strip_prefix('>') else {
                    break;
                };
                continuation = rest.strip_prefix(' ').unwrap_or(rest);
            }
            formula.push('\n');
            formula.push_str(continuation);
        }
        if formula.chars().all(|c| c.is_whitespace() || c == '\\') {
            continue;
        }
        let token = placeholder(
            marker,
            blocks,
            Block {
                info: "math".into(),
                source: formula,
                inline,
                pos,
            },
        );
        result.push_str(&source[cursor..start]);
        let breaks =
            format!("\n{}", "> ".repeat(depth)).repeat(source[start..end].matches('\n').count());
        result.push_str(&token);
        result.push_str(&breaks);
        cursor = end;
    }
    result.push_str(&source[cursor..]);
    result
}

impl Document {
    pub(crate) fn options() -> Options<'static> {
        let mut opts = Options::default();
        let ext = &mut opts.extension;
        ext.table = true;
        ext.strikethrough = true;
        ext.autolink = true;
        ext.alerts = true;
        ext.tasklist = true;
        ext.footnotes = true;
        ext.math_dollars = true;
        opts.render.r#unsafe = true;
        opts.render.sourcepos = true;
        opts.render.tasklist_classes = true;
        opts
    }

    pub fn parse(input: &str, report: &mut ConversionReport) -> Self {
        let opts = Self::options();
        let mut blocks = vec![];
        let source = strip_frontmatter(&clean(input, report));
        let mut marker = "data-md2cfl-block".to_string();
        let lower = source.to_ascii_lowercase();
        while lower.contains(&marker) {
            marker.push('x');
        }
        let source = extra_math(&source, &opts, &marker, &mut blocks);
        let arena = Arena::new();
        let root = parse_document(&arena, &source, &opts);
        for node in root.descendants() {
            let mut d = node.data.borrow_mut();
            let p = d.sourcepos.start;
            let pos = SourceSpan::at(p.line, p.column);
            let block = match &d.value {
                NodeValue::CodeBlock(c) => Block {
                    info: c.info.clone(),
                    source: c.literal.clone(),
                    inline: false,
                    pos,
                },
                NodeValue::Math(m) => Block {
                    info: "math".into(),
                    source: m.literal.clone(),
                    inline: !m.display_math,
                    pos,
                },
                _ => continue,
            };
            d.value = NodeValue::Raw(placeholder(&marker, &mut blocks, block));
        }
        let mut html = String::new();
        format_html(root, &opts, &mut html).expect("formatting HTML into String cannot fail");
        Self {
            html: Html::parse_fragment(&html),
            blocks,
            marker,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn strips_yaml_frontmatter_and_preserves_line_numbers() {
        let src = "---\ntitle: Architecture\ntags:\n  - core\n---\n\n# Heading\n";
        let stripped = strip_frontmatter(src);
        assert!(!stripped.contains("title:"));
        assert_eq!(stripped.lines().nth(6), Some("# Heading"));
    }

    #[test]
    fn preserves_commonmark_setext_or_thematic_break() {
        let src = "---\nfoo\n---\n";
        assert_eq!(strip_frontmatter(src), src);
    }

    #[test]
    fn extra_math_skips_escaped_closing_delimiters_and_tracks_char_columns() {
        let mut report = ConversionReport::new(Path::new("test.md"), true);
        let doc = Document::parse(r"中文 \(a \\) + b\)", &mut report);
        assert_eq!(doc.blocks.len(), 1);
        assert_eq!(doc.blocks[0].source, r"a \\) + b");
        assert_eq!(doc.blocks[0].pos.line, Some(1));
        assert_eq!(doc.blocks[0].pos.column, Some(4));
    }
}
