//! Safe SVG validation and deterministic PNG rasterization via `resvg`.

use super::{RenderError, RenderResult, SC, SC_FACE, STIX, STIX_FACE};
use regex::Regex;
use resvg::{
    tiny_skia::{Color, Pixmap, Transform},
    usvg,
};
use std::sync::LazyLock;

fn validate(svg: &str) -> RenderResult<bool> {
    static URL_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)url\s*\(\s*["']?([^'")]+)"#).expect("valid url regex"));

    let doc = roxmltree::Document::parse(svg)
        .map_err(|e| RenderError::InvalidSvg(format!("invalid SVG XML: {e}")))?;
    let root = doc.root_element();
    if root.tag_name().name() != "svg" {
        return Err(RenderError::InvalidSvg(
            "SVG root element must be <svg>".into(),
        ));
    }
    let has_view = root.has_attribute("viewBox");
    for dim in ["width", "height"] {
        let value = root.attribute(dim).unwrap_or("auto");
        if !has_view && (value == "auto" || value.ends_with('%')) {
            return Err(RenderError::InvalidSvg(
                "SVG is missing explicit dimensions or viewBox".into(),
            ));
        }
    }
    let check_css = |css: &str| -> RenderResult<()> {
        if css.to_lowercase().contains("@import") || css.contains('\\') {
            return Err(RenderError::ExternalResourceBlocked(
                "CSS @import or escaped URLs are blocked in SVG".into(),
            ));
        }
        for cap in URL_RE.captures_iter(css) {
            if !cap[1].starts_with('#') && !cap[1].starts_with("data:font/woff2;base64,") {
                return Err(RenderError::ExternalResourceBlocked(
                    "external url() references are blocked in SVG".into(),
                ));
            }
        }
        Ok(())
    };
    let sc = &*SC_FACE;
    let math = &*STIX_FACE;
    for n in doc.descendants() {
        let tag = n.tag_name().name().to_ascii_lowercase();
        if n.is_text()
            && n.ancestors().any(|p| p.has_tag_name("text"))
            && !n
                .ancestors()
                .any(|p| matches!(p.tag_name().name(), "title" | "desc"))
        {
            for ch in n.text().unwrap_or_default().chars().filter(|c| {
                !c.is_whitespace()
                    && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{fe0e}' | '\u{fe0f}')
            }) {
                if sc.glyph_index(ch).is_none() && math.glyph_index(ch).is_none() {
                    return Err(RenderError::Failed(format!(
                        "embedded fonts lack glyph for character '{ch}' (U+{:04X})",
                        ch as u32
                    )));
                }
            }
        }
        if n.is_pi()
            || matches!(
                tag.as_str(),
                "script" | "foreignobject" | "iframe" | "set" | "object" | "embed" | "link"
            )
            || tag.starts_with("animate")
        {
            return Err(RenderError::ExternalResourceBlocked(format!(
                "disallowed SVG element or processing instruction: {tag}"
            )));
        }
        if n.attribute("aria-roledescription") == Some("error")
            || n.attribute("class").unwrap_or("").contains("error-icon")
        {
            return Err(RenderError::InvalidSvg(
                "renderer emitted an error placeholder graphic".into(),
            ));
        }
        if tag == "style" {
            for t in n.children().filter_map(|c| c.text()) {
                check_css(t)?;
            }
        }
        for a in n.attributes() {
            let key = a.name().to_ascii_lowercase();
            if key.starts_with("on")
                || key == "base"
                || (matches!(key.as_str(), "href" | "src") && !a.value().starts_with('#'))
            {
                return Err(RenderError::ExternalResourceBlocked(format!(
                    "disallowed SVG attribute '{key}'"
                )));
            }
            if key == "style" || a.value().to_lowercase().contains("url") {
                check_css(a.value())?;
            }
        }
    }
    Ok(root.tag_name().namespace().is_none())
}

fn ensure_svg_xmlns(svg: &str, missing_xmlns: bool) -> String {
    if !missing_xmlns {
        return svg.to_owned();
    }
    if let Ok(doc) = roxmltree::Document::parse(svg) {
        let start = doc.root_element().range().start;
        if svg.get(start..start + 4) == Some("<svg") {
            let mut out = String::with_capacity(svg.len() + 36);
            out.push_str(&svg[..start + 4]);
            out.push_str(r#" xmlns="http://www.w3.org/2000/svg""#);
            out.push_str(&svg[start + 4..]);
            return out;
        }
    }
    svg.to_owned()
}

const SC_KEY: usvg::FontKey = usvg::FontKey(0);
const STIX_KEY: usvg::FontKey = usvg::FontKey(1);

struct EmbeddedFonts;

impl usvg::FontResolver for EmbeddedFonts {
    fn select_font(&self, font: &usvg::Font) -> Option<usvg::FontKey> {
        for family in font.families() {
            if let usvg::FontFamily::Named(name) = family {
                if name.eq_ignore_ascii_case("STIX Two Math") {
                    return Some(STIX_KEY);
                }
                if name.eq_ignore_ascii_case("Noto Sans SC") {
                    return Some(SC_KEY);
                }
            }
        }
        Some(SC_KEY)
    }

    fn select_fallback(
        &self,
        c: char,
        _font: &usvg::Font,
        used: &[usvg::FontKey],
    ) -> Option<usvg::FontKey> {
        if !used.contains(&SC_KEY) && SC_FACE.glyph_index(c).is_some() {
            return Some(SC_KEY);
        }
        if !used.contains(&STIX_KEY) && STIX_FACE.glyph_index(c).is_some() {
            return Some(STIX_KEY);
        }
        None
    }

    fn load(&self, key: usvg::FontKey) -> Option<usvg::FontData> {
        match key {
            SC_KEY => Some(usvg::FontData::new(SC, 0)),
            STIX_KEY => Some(usvg::FontData::new(STIX, 0)),
            _ => None,
        }
    }
}

/// Validate an SVG string and rasterize it into a PNG image with logical dimensions.
pub fn png(svg: &str, kind: &str, theme: &str, scale: u32) -> RenderResult<(Vec<u8>, u32, u32)> {
    let missing_xmlns = validate(svg)?;
    let opts = usvg::Options {
        font_size: 16.,
        font_family: "Noto Sans SC".into(),
        ..Default::default()
    };
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _, _| None),
            resolve_data: Box::new(|_, _, _, _| None),
        },
        font: &EmbeddedFonts,
    };
    let normalized = ensure_svg_xmlns(svg, missing_xmlns);
    let tree = usvg::Tree::from_str(&normalized, &opts, &resolvers)
        .map_err(|e| RenderError::InvalidSvg(format!("failed to parse SVG: {e}")))?;
    let size = tree.size();
    let (w, h) = (size.width().ceil() as f64, size.height().ceil() as f64);
    let factor = (scale as f64)
        .min(8192. / w.max(h))
        .min((32_000_000. / (w * h)).sqrt());
    let (x, y) = (
        (w * factor).floor().max(1.) as u32,
        (h * factor).floor().max(1.) as u32,
    );
    let mut pixels = Pixmap::new(x, y)
        .ok_or_else(|| RenderError::InvalidSvg("invalid SVG dimensions".into()))?;
    let bg = match (kind, theme) {
        ("math", _) => Color::TRANSPARENT,
        ("mermaid", "dark") => Color::from_rgba8(31, 32, 32, 255),
        _ => Color::WHITE,
    };
    pixels.fill(bg);
    let blank = pixels.pixels()[0];
    resvg::render(
        &tree,
        Transform::from_scale(x as f32 / size.width(), y as f32 / size.height()),
        &mut pixels.as_mut(),
    );
    if !pixels.pixels().iter().any(|p| *p != blank) {
        return Err(RenderError::InvalidSvg("rendered image is empty".into()));
    }
    let encoded = pixels
        .encode_png()
        .map_err(|e| RenderError::Failed(format!("failed to encode PNG: {e}")))?;
    Ok((encoded, w as u32, h as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_stix_only_math_symbol_via_fallback() {
        // U+211D (ℝ) is present in STIX Two Math; verify it passes validation and renders non-blank.
        let ch = '\u{211d}';
        assert!(STIX_FACE.glyph_index(ch).is_some());
        let svg = format!(
            r#"<svg viewBox="0 0 60 40"><text x="10" y="30" font-size="24">{ch}</text></svg>"#
        );
        let (bytes, w, h) = png(&svg, "svg", "default", 1).unwrap();
        assert_eq!((w, h), (60, 40));
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[test]
    fn injects_xmlns_even_when_comment_contains_svg_and_text_contains_xmlns() {
        let svg = r#"<!-- <svg> comment --><svg viewBox="0 0 120 30"><text x="4" y="20">xmlns=demo</text></svg>"#;
        let (bytes, w, h) = png(svg, "svg", "default", 1).unwrap();
        assert_eq!((w, h), (120, 30));
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    }
}
