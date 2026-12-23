//! Markmap mind-map renderer built by extracting a Markdown tree into DOT.

use super::{RenderError, RenderResult};
use comrak::{Arena, Options, nodes::NodeValue, parse_document};

pub fn render(s: &str) -> RenderResult<String> {
    let arena = Arena::new();
    let root = parse_document(&arena, s, &Options::default());
    let mut dot = String::from("digraph { rankdir=LR; node [shape=box,style=rounded];");
    let mut stack = Vec::new();
    for (id, node) in root.descendants().enumerate() {
        let level = match &node.data.borrow().value {
            NodeValue::Heading(h) => h.level as usize,
            NodeValue::Item(_) => {
                6 + node
                    .ancestors()
                    .filter(|n| matches!(n.data.borrow().value, NodeValue::Item(_)))
                    .count()
            }
            _ => continue,
        };
        let start = if level > 6 {
            node.first_child().unwrap_or(node)
        } else {
            node
        };
        let mut text = String::new();
        for child in start.descendants() {
            match &child.data.borrow().value {
                NodeValue::Text(t) => text.push_str(t),
                NodeValue::Code(c) => text.push_str(&c.literal),
                _ => {}
            }
        }
        while stack.last().is_some_and(|&(depth, _)| depth >= level) {
            stack.pop();
        }
        let escaped =
            serde_json::to_string(&text).map_err(|e| RenderError::Failed(e.to_string()))?;
        dot.push_str(&format!("n{id} [label={escaped}];"));
        if let Some((_, p)) = stack.last() {
            dot.push_str(&format!("n{p}->n{id};"));
        }
        stack.push((level, id));
    }
    if stack.is_empty() {
        return Err(RenderError::Failed(
            "markmap requires at least one heading or list item".into(),
        ));
    }
    super::graph(&(dot + "}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_heading_and_nested_list_tree() {
        let svg = render("# Root\n## Branch\n- Leaf `code`").unwrap();
        assert!(svg.contains("<svg") && svg.contains("Root") && svg.contains("Leaf code"));
    }

    #[test]
    fn rejects_plain_paragraph_without_structure() {
        assert!(render("just plain text").is_err());
    }
}
