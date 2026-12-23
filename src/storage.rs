//! Translation from sanitized HTML DOM + extracted blocks into Confluence Cloud Storage XHTML.

use crate::{
    assets::{Assets, Resource},
    diagnostics::{ConversionReport, Issue, SourceSpan},
    document::{Block, Document},
    render,
};
use ego_tree::NodeId;
use percent_encoding::percent_decode_str;
use quick_xml::{
    Writer,
    events::{BytesCData, BytesEnd, BytesStart, BytesText, Event},
};
use scraper::ElementRef;
use std::collections::{HashMap, HashSet};

struct Xml(Writer<Vec<u8>>);

impl Xml {
    fn emit(&mut self, event: Event<'_>) {
        self.0
            .write_event(event)
            .expect("writing XML to Vec<u8> cannot fail");
    }

    fn start(&mut self, name: &str, attrs: &[(&str, &str)]) {
        let mut tag = BytesStart::new(name);
        for &(k, v) in attrs {
            tag.push_attribute((k, v));
        }
        self.emit(Event::Start(tag));
    }

    fn end(&mut self, name: &str) {
        self.emit(Event::End(BytesEnd::new(name)));
    }

    fn text(&mut self, s: &str) {
        self.emit(Event::Text(BytesText::new(s)));
    }

    fn field(&mut self, name: &str, value: &str) {
        self.start(name, &[]);
        self.text(value);
        self.end(name);
    }

    fn macro_start(&mut self, name: &str) {
        self.start(
            "ac:structured-macro",
            &[("ac:name", name), ("ac:schema-version", "1")],
        );
    }

    fn parameter(&mut self, name: &str, value: &str) {
        self.start("ac:parameter", &[("ac:name", name)]);
        self.text(value);
        self.end("ac:parameter");
    }

    fn code(&mut self, source: &str, lang: &str) {
        self.macro_start("code");
        if !lang.is_empty() {
            self.parameter("language", map_code_language(lang));
        }
        self.start("ac:plain-text-body", &[]);
        for chunk in BytesCData::escaped(source) {
            self.emit(Event::CData(chunk));
        }
        self.end("ac:plain-text-body");
        self.end("ac:structured-macro");
    }

    fn attachment(&mut self, name: &str) {
        self.start("ri:attachment", &[("ri:filename", name)]);
        self.end("ri:attachment");
    }

    fn image(&mut self, r: &Resource, el: Option<ElementRef<'_>>, inline: bool) {
        let mut attrs = vec![];
        if inline {
            attrs.push(("ac:display", "inline"));
        }
        let mut dimensions = false;
        if let Some(el) = el {
            for (key, attr) in [
                ("alt", "ac:alt"),
                ("title", "ac:title"),
                ("width", "ac:width"),
                ("height", "ac:height"),
            ] {
                if let Some(v) = el.attr(key).filter(|s| !s.is_empty()) {
                    if matches!(key, "width" | "height") {
                        if v.parse::<u32>().is_err() {
                            continue;
                        }
                        dimensions = true;
                    }
                    attrs.push((attr, v));
                }
            }
        }
        let (w, h);
        if !dimensions && let Some((x, y)) = r.size {
            w = x.to_string();
            h = y.to_string();
            attrs.extend([("ac:width", &w as &str), ("ac:height", &h as &str)]);
        }
        self.start("ac:image", &attrs);
        if r.remote {
            self.start("ri:url", &[("ri:value", &r.name)]);
            self.end("ri:url");
        } else {
            self.attachment(&r.name);
        }
        self.end("ac:image");
    }
}

fn map_code_language(lang: &str) -> &str {
    match lang {
        "py" | "python3" => "python",
        "js" | "jsx" | "mjs" | "cjs" => "javascript",
        "ts" | "tsx" => "typescript",
        "sh" | "shell" | "zsh" | "shellsession" | "console" => "bash",
        "yml" => "yaml",
        "c++" | "cc" | "cxx" => "cpp",
        "c#" | "cs" => "csharp",
        "rs" => "rust",
        "rb" => "ruby",
        "kt" | "kts" => "kotlin",
        "golang" => "go",
        "md" => "markdown",
        "dockerfile" => "docker",
        "ps1" | "pwsh" => "powershell",
        s => s,
    }
}

fn is_unsafe_link_scheme(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("javascript:") || lower.starts_with("vbscript:") || lower.starts_with("data:")
}

fn position(el: ElementRef) -> SourceSpan {
    std::iter::once(el)
        .chain(el.ancestors().filter_map(ElementRef::wrap))
        .find_map(|e| {
            let mut p = e.attr("data-sourcepos")?.split([':', '-']);
            Some(SourceSpan::at(
                p.next()?.parse().ok()?,
                p.next()?.parse().ok()?,
            ))
        })
        .unwrap_or_default()
}

fn skip(el: ElementRef) -> bool {
    matches!(
        el.value().name(),
        "script"
            | "style"
            | "iframe"
            | "object"
            | "embed"
            | "template"
            | "head"
            | "svg"
            | "math"
            | "noscript"
            | "input"
            | "textarea"
            | "button"
            | "form"
    ) || el.value().name().contains(':')
}

fn slug(text: &str) -> String {
    let s = text
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace() || matches!(c, '-' | '_'))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-");
    if s.is_empty() { "section".into() } else { s }
}

#[derive(Default)]
struct Anchors {
    ids: HashMap<NodeId, String>,
    targets: HashMap<String, String>,
}

impl Anchors {
    fn index(doc: &Document, report: &mut ConversionReport) -> Self {
        let mut anchors = Self::default();
        let mut used = HashSet::new();
        let mut headings = vec![];
        for e in doc.html.root_element().descendent_elements() {
            if skip(e) || e.ancestors().filter_map(ElementRef::wrap).any(skip) {
                continue;
            }
            if let Some(raw_id) = e
                .attr("id")
                .or_else(|| e.attr("name").filter(|_| e.value().name() == "a"))
                .filter(|s| !s.is_empty())
            {
                // Comrak percent-encodes both ends of footnote links, including
                // the HTML id. User-authored HTML ids remain literal.
                let footnote = e.attr("data-footnote-ref").is_some()
                    || (e.value().name() == "li"
                        && raw_id.starts_with("fn-")
                        && e.ancestors()
                            .filter_map(ElementRef::wrap)
                            .any(|parent| parent.attr("data-footnotes").is_some()));
                let decoded;
                let id = if footnote {
                    decoded = percent_decode_str(raw_id).decode_utf8_lossy();
                    decoded.as_ref()
                } else {
                    raw_id
                };
                if used.insert(id.to_owned()) {
                    anchors.ids.insert(e.id(), id.into());
                    anchors.targets.insert(id.into(), id.into());
                } else {
                    report.warn(
                        Issue::new("ANCHOR_DUPLICATE", format!("duplicate anchor '{id}'")),
                        position(e),
                        None,
                    );
                }
            }
            if matches!(e.value().name(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
                headings.push(e);
            }
        }
        for e in headings {
            let title = e.text().collect::<String>();
            let base = slug(&title);
            let mut id = base.clone();
            let mut n = 0;
            while used.contains(&id) && anchors.ids.get(&e.id()) != Some(&id) {
                n += 1;
                id = format!("{base}-{n}");
            }
            used.insert(id.clone());
            let target = anchors
                .ids
                .entry(e.id())
                .or_insert_with(|| id.clone())
                .clone();
            anchors.targets.insert(id, target.clone());
            anchors.targets.entry(title.trim().into()).or_insert(target);
        }
        anchors
    }
}

struct Storage<'a> {
    xml: Xml,
    doc: &'a Document,
    anchors: Anchors,
    assets: &'a mut Assets,
    report: &'a mut ConversionReport,
    task: u32,
}

impl Storage<'_> {
    fn children(&mut self, el: ElementRef) {
        for child in el.children() {
            if let Some(t) = child.value().as_text() {
                self.xml.text(t);
            } else if let Some(e) = ElementRef::wrap(child) {
                self.element(e);
            }
        }
    }

    fn anchor(&mut self, e: ElementRef) {
        if let Some(id) = self.anchors.ids.get(&e.id()) {
            self.xml.macro_start("anchor");
            self.xml.parameter("", id);
            self.xml.end("ac:structured-macro");
        }
    }

    fn element(&mut self, e: ElementRef) {
        if skip(e) {
            return;
        }
        if let Some(b) = e
            .attr(&self.doc.marker)
            .and_then(|i| i.parse::<usize>().ok())
            .and_then(|i| self.doc.blocks.get(i))
        {
            self.block(b);
            return;
        }
        let inside = matches!(e.value().name(), "li" | "td" | "th");
        if !inside {
            self.anchor(e);
        }
        let class = e.attr("class").unwrap_or("");
        let tag = match e.value().name() {
            "kbd" | "tt" => "code",
            "b" => "strong",
            "i" => "em",
            "s" | "strike" => "del",
            t => t,
        };
        match tag {
            "a" if e.attr("href").is_some() => {
                self.link(e, e.attr("href").expect("href checked above"))
            }
            "details" => self.details(e),
            "img" => self.image(e),
            "pre" => self.xml.code(&e.text().collect::<String>(), ""),
            "ul" | "ol" if class.contains("contains-task-list") => self.tasks(e),
            "div" if class.contains("markdown-alert") => {
                let kind = if class.contains("-tip") {
                    "tip"
                } else if class.contains("-warning") || class.contains("-caution") {
                    "warning"
                } else if class.contains("-important") {
                    "note"
                } else {
                    "info"
                };
                self.xml.macro_start(kind);
                self.xml.start("ac:rich-text-body", &[]);
                self.children(e);
                self.xml.end("ac:rich-text-body");
                self.xml.end("ac:structured-macro");
            }
            "p" if class == "markdown-alert-title" => {}
            "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "strong" | "em" | "del" | "code"
            | "u" | "sup" | "sub" | "blockquote" | "ul" | "ol" | "li" | "br" | "hr" | "table"
            | "thead" | "tbody" | "tfoot" | "tr" | "th" | "td" | "dl" | "dt" | "dd" | "div"
            | "span" => {
                let mut attrs = vec![];
                if matches!(tag, "th" | "td") {
                    let align = match e.attr("align") {
                        Some("right") => "text-align: right;",
                        Some("center") => "text-align: center;",
                        Some("left") => "text-align: left;",
                        _ => "",
                    };
                    if !align.is_empty() {
                        attrs.push(("style", align));
                    }
                    for key in ["rowspan", "colspan"] {
                        if let Some(v) = e.attr(key).filter(|v| v.parse::<u16>().is_ok()) {
                            attrs.push((key, v));
                        }
                    }
                }
                if tag == "ol"
                    && let Some(v) = e.attr("start").filter(|v| v.parse::<u32>().is_ok())
                {
                    attrs.push(("start", v));
                }
                self.xml.start(tag, &attrs);
                if inside {
                    self.anchor(e);
                }
                self.children(e);
                self.xml.end(tag);
            }
            _ => self.children(e),
        }
    }

    fn details(&mut self, el: ElementRef) {
        self.xml.macro_start("expand");
        // A macro title can only contain plain text. Keep a rich summary
        // in the body so that its formatting and links survive.
        let summary = el
            .child_elements()
            .find(|c| c.value().name() == "summary")
            .filter(|c| c.child_elements().next().is_none());
        if let Some(s) = summary {
            self.xml
                .parameter("title", s.text().collect::<String>().trim());
        }
        self.xml.start("ac:rich-text-body", &[]);
        for child in el.children() {
            if let Some(e) = ElementRef::wrap(child) {
                if Some(e) == summary {
                    self.anchor(e);
                } else {
                    self.element(e);
                }
            } else if let Some(t) = child.value().as_text() {
                self.xml.text(t);
            }
        }
        self.xml.end("ac:rich-text-body");
        self.xml.end("ac:structured-macro");
    }

    fn tasks(&mut self, e: ElementRef) {
        let mut group = "";
        for item in e.child_elements() {
            let input = item
                .child_elements()
                .flat_map(|c| std::iter::once(c).chain(c.child_elements()))
                .find(|c| c.value().name() == "input" && c.attr("type") == Some("checkbox"));
            let name = if input.is_some() {
                "ac:task-list"
            } else {
                e.value().name()
            };
            if name != group {
                if !group.is_empty() {
                    self.xml.end(group);
                }
                self.xml.start(name, &[]);
                group = name;
            }
            if let Some(box_el) = input {
                self.task += 1;
                self.xml.start("ac:task", &[]);
                self.xml.field("ac:task-id", &self.task.to_string());
                self.xml.field(
                    "ac:task-status",
                    if box_el.attr("checked").is_some() {
                        "complete"
                    } else {
                        "incomplete"
                    },
                );
                self.xml.start("ac:task-body", &[]);
                self.children(item);
                self.xml.end("ac:task-body");
                self.xml.end("ac:task");
            } else {
                self.element(item);
            }
        }
        if !group.is_empty() {
            self.xml.end(group);
        }
    }

    fn block(&mut self, b: &Block) {
        let lang = b
            .info
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if let Some(engine) = render::lookup(&lang) {
            match self.assets.render(engine, &b.source, None) {
                Ok(r) => {
                    self.xml.image(&r, None, b.inline);
                    return;
                }
                Err(err) => self.report.warn(err, b.pos, Some(engine.kind)),
            }
        }
        if b.inline {
            self.xml.field("code", &b.source);
        } else {
            self.xml.code(&b.source, &lang);
        }
    }

    fn image(&mut self, e: ElementRef) {
        let src = e.attr("src").unwrap_or("");
        match self.assets.resolve(src, true) {
            Ok(r) => self.xml.image(&r, Some(e), false),
            Err(err) => {
                let svg = matches!(
                    err.code.as_str(),
                    "INVALID_SVG" | "EXTERNAL_RESOURCE_BLOCKED"
                );
                self.report.warn(err, position(e), svg.then_some("svg"));
                if crate::assets::remote(src) {
                    self.xml.image(&Resource::url(src), Some(e), false);
                } else {
                    self.xml.field(
                        "code",
                        &format!("![{}]({src})", e.attr("alt").unwrap_or("")),
                    );
                }
            }
        }
    }

    fn link(&mut self, e: ElementRef, url: &str) {
        if url.is_empty() {
            return self.children(e);
        }
        if let Some(id) = url.strip_prefix('#') {
            let decoded = percent_decode_str(id).decode_utf8_lossy();
            let target = self
                .anchors
                .targets
                .get(decoded.as_ref())
                .or_else(|| self.anchors.targets.get(&slug(&decoded)));
            if target.is_none() {
                self.report.warn(
                    Issue::new("ANCHOR_NOT_FOUND", format!("anchor not found: '{decoded}'")),
                    position(e),
                    None,
                );
            }
            self.xml.start(
                "ac:link",
                &[("ac:anchor", target.map(String::as_str).unwrap_or(&decoded))],
            );
        } else if crate::assets::remote(url)
            || url.to_ascii_lowercase().starts_with("mailto:")
            || url.to_ascii_lowercase().starts_with("tel:")
        {
            self.xml.start("a", &[("href", url)]);
            self.children(e);
            self.xml.end("a");
            return;
        } else if is_unsafe_link_scheme(url) {
            self.report.warn(
                Issue::new(
                    "UNSAFE_LINK_BLOCKED",
                    format!("blocked unsafe link URI scheme: {url}"),
                ),
                position(e),
                None,
            );
            self.children(e);
            return;
        } else {
            match self.assets.resolve(url, false) {
                Ok(r) => {
                    self.xml.start("ac:link", &[]);
                    self.xml.attachment(&r.name);
                }
                Err(err) => {
                    self.report.warn(err, position(e), None);
                    self.children(e);
                    self.xml.text(&format!(" ({url})"));
                    return;
                }
            }
        }
        self.xml.start("ac:link-body", &[]);
        self.children(e);
        self.xml.end("ac:link-body");
        self.xml.end("ac:link");
    }
}

/// Convert a parsed Markdown [`Document`] into a Confluence Cloud Storage XHTML fragment.
pub fn convert<'a>(
    doc: &'a Document,
    assets: &'a mut Assets,
    report: &'a mut ConversionReport,
) -> String {
    let mut storage = Storage {
        xml: Xml(Writer::new(vec![])),
        doc,
        anchors: Anchors::index(doc, report),
        assets,
        report,
        task: 0,
    };
    storage.children(doc.html.root_element());
    let output =
        String::from_utf8(storage.xml.0.into_inner()).expect("XML writer produces valid UTF-8");
    if output.trim().is_empty() {
        "<p></p>".into()
    } else {
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_common_code_language_aliases() {
        assert_eq!(map_code_language("ts"), "typescript");
        assert_eq!(map_code_language("rs"), "rust");
        assert_eq!(map_code_language("zsh"), "bash");
        assert_eq!(map_code_language("dockerfile"), "docker");
        assert_eq!(map_code_language("sql"), "sql");
    }

    #[test]
    fn detects_unsafe_link_schemes() {
        assert!(is_unsafe_link_scheme("javascript:alert(1)"));
        assert!(is_unsafe_link_scheme("  DATA:text/html,hi"));
        assert!(is_unsafe_link_scheme("vbscript:msgbox(1)"));
        assert!(!is_unsafe_link_scheme("https://example.com"));
        assert!(!is_unsafe_link_scheme("docs/guide.pdf"));
    }
}
