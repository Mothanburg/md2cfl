//! Embedded offline diagram, chart, and LaTeX math renderers.

mod markmap;
pub mod raster;
mod registry;
#[cfg(feature = "vega")]
mod vega;
pub mod worker;

pub use registry::{Engine, help, lookup, print_engines};

use regex::Regex;
use std::sync::LazyLock;

pub(crate) const SC: &[u8] = include_bytes!("../../assets/fonts/notosanssc.ttf");
pub(crate) const STIX: &[u8] = include_bytes!("../../assets/fonts/stixtwomath.ttf");

pub(crate) static SC_FACE: LazyLock<ttf_parser::Face<'static>> = LazyLock::new(|| {
    ttf_parser::Face::parse(SC, 0).expect("embedded Noto Sans SC font must be valid")
});

pub(crate) static STIX_FACE: LazyLock<ttf_parser::Face<'static>> = LazyLock::new(|| {
    ttf_parser::Face::parse(STIX, 0).expect("embedded STIX Two Math font must be valid")
});

/// Structured render failure category used to map cleanly to diagnostic codes.
#[derive(Debug)]
pub enum RenderError {
    ExternalResourceBlocked(String),
    InvalidSvg(String),
    Failed(String),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ExternalResourceBlocked(msg) | Self::InvalidSvg(msg) | Self::Failed(msg) => {
                f.write_str(msg)
            }
        }
    }
}

impl std::error::Error for RenderError {}

impl From<anyhow::Error> for RenderError {
    fn from(err: anyhow::Error) -> Self {
        Self::Failed(err.to_string())
    }
}

pub type RenderResult<T> = std::result::Result<T, RenderError>;

/// Measure text width in logical pixels using the cached embedded CJK font.
pub(crate) fn width(text: &str, size: f64) -> f64 {
    let face = &*SC_FACE;
    let upem = face.units_per_em() as f64;
    text.chars()
        .map(|c| {
            face.glyph_index(c)
                .and_then(|g| face.glyph_hor_advance(g))
                .unwrap_or(face.units_per_em()) as f64
        })
        .sum::<f64>()
        * size
        / upem
}

fn check_external_resources(kind: &str, source: &str) -> RenderResult<()> {
    static GRAPHVIZ_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:image|imagepath|shapefile|fontpath|stylesheet)\s*=|<\s*img\b")
            .expect("valid graphviz regex")
    });
    static D2_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\.\.\.@|(?:^|[;\s.{])(?:icon|link|image)\s*:").expect("valid d2 regex")
    });
    static PLANTUML_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?im)^\s*!\s*(?:include|includeurl|includesub|pragma|import|theme)\b|<\s*(?:img|image)\b|\bfile:|%\s*[a-zA-Z_][a-zA-Z0-9_]*\s*\(",
        )
        .expect("valid plantuml regex")
    });
    static MERMAID_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)@\{\s*(?:img|image)\s*:|<\s*img\b|\bfile:|(?m)^\s*click\s+")
            .expect("valid mermaid regex")
    });

    let matched = match kind {
        "graphviz" => GRAPHVIZ_RE.is_match(source),
        "d2" => D2_RE.is_match(source),
        "plantuml" => PLANTUML_RE.is_match(source),
        "mermaid" => MERMAID_RE.is_match(source),
        _ => false,
    };
    if matched {
        return Err(RenderError::ExternalResourceBlocked(
            "external resources or preprocessor imports are blocked in diagram source".into(),
        ));
    }
    Ok(())
}

fn d2(s: &str) -> RenderResult<String> {
    use d2_rs_language::compiler;
    struct Measure;
    impl compiler::GraphMeasurer for Measure {
        fn measure(&self, label: &str) -> d2_rs_core::Size {
            d2_rs_core::Size {
                width: label.lines().map(|l| width(l, 16.)).fold(0., f64::max) + 40.,
                height: 24. * label.lines().count() as f64 + 28.,
            }
        }
    }
    let parsed = d2_rs_language::parse("", s.as_bytes(), None);
    if let Some(e) = parsed.error {
        return Err(RenderError::Failed(e.to_string()));
    }
    let (c, root) = compiler::compile_ir(d2_rs_core::ast::Shared::new(parsed.map))
        .map_err(|e| RenderError::Failed(e.to_string()))?;
    if let Some(e) = c.errors.first() {
        return Err(RenderError::Failed(e.to_string()));
    }
    let (g, labels, styles) =
        compiler::lower_render_graph_with_measurer(&c, root, &Measure, false, false)
            .map_err(|e| RenderError::Failed(e.to_string()))?;
    let layout = d2_rs_layout::LayoutDispatcher
        .layout_compiled_with_cancellation(
            &g,
            d2_rs_layout::EngineKind::Dagre,
            &Default::default(),
            None,
        )
        .map_err(|e| RenderError::Failed(e.to_string()))?;
    let svg = d2_rs_render::render_d2svg(&g, &layout, &labels, &styles, &Default::default(), false)
        .map_err(|e| RenderError::Failed(e.to_string()))?;
    String::from_utf8(svg).map_err(|e| RenderError::Failed(e.to_string()))
}

pub(crate) fn graph(s: &str) -> RenderResult<String> {
    let mut g =
        graphviz_pure_parser::parse_dot(s).map_err(|e| RenderError::Failed(e.to_string()))?;
    graphviz_pure_layout::layout_graph(&mut g, graphviz_pure_layout::LayoutEngine::Dot)
        .map_err(|e| RenderError::Failed(e.to_string()))?;
    let svg =
        graphviz_pure_render::render_svg(&g).map_err(|e| RenderError::Failed(e.to_string()))?;
    let start = svg
        .find("<svg")
        .ok_or_else(|| RenderError::Failed("graphviz produced no SVG element".into()))?;
    Ok(svg[start..].into())
}

/// Generate an SVG string for a single diagram, chart, or formula block.
pub fn generate(kind: &str, s: &str, theme: &str) -> RenderResult<String> {
    if s.trim().is_empty() {
        return Err(RenderError::Failed("diagram source is empty".into()));
    }
    check_external_resources(kind, s)?;
    match kind {
        "mermaid" => {
            use merman::{
                OperationControl, RenderOutput, RenderRequest, Renderer, SvgRequest,
                svg::SvgPipeline,
            };
            let mut req = SvgRequest::default();
            req.options.diagram_id = Some("diagram".into());
            req.pipeline = Some(SvgPipeline::resvg_safe());
            let source = format!("%%{{init: {{\"theme\":\"{theme}\"}}}}%%\n{s}");
            let RenderOutput::Svg(Some(svg)) = Renderer::new()
                .render(RenderRequest::svg(&source, OperationControl::new(), req))
                .map_err(|e| RenderError::Failed(e.to_string()))?
            else {
                return Err(RenderError::Failed("unrecognized Mermaid diagram".into()));
            };
            Ok(svg.svg().into())
        }
        "math" => Ok(mathra::convert(
            s.trim(),
            &mathra::Options {
                strict: true,
                fallback_fonts: vec![
                    mathra::font::FallbackFont::load(SC.to_vec())
                        .map_err(|e| RenderError::Failed(e.to_string()))?,
                ],
                font: mathra::font::MathFont::load(STIX.to_vec())
                    .map_err(|e| RenderError::Failed(e.to_string()))?,
                ..Default::default()
            },
        )
        .map_err(|e| RenderError::Failed(e.to_string()))?
        .svg),
        "markmap" => markmap::render(s),
        "graphviz" => graph(s),
        "d2" => d2(s),
        "plantuml" => {
            puml::render_source_to_svg(s).map_err(|e| RenderError::Failed(format!("{e:?}")))
        }
        "aafigure" => Ok(svgbob::to_svg(s)),
        "wavedrom" => {
            let data: serde_json::Value = json5::from_str(s)
                .or_else(|_| serde_yaml_ng::from_str(s))
                .map_err(|e| RenderError::Failed(e.to_string()))?;
            if !data["signal"].as_array().is_some_and(|a| !a.is_empty()) {
                return Err(RenderError::Failed(
                    "only WaveDrom signal timing diagrams are supported".into(),
                ));
            }
            let figure = wavedrom::Figure::from_json5(&data.to_string())
                .map_err(|e| RenderError::Failed(e.to_string()))?;
            let mut out = vec![];
            figure
                .assemble()
                .write_svg(&mut out)
                .map_err(|e| RenderError::Failed(e.to_string()))?;
            String::from_utf8(out).map_err(|e| RenderError::Failed(e.to_string()))
        }
        "svg" => Ok(s.into()),
        #[cfg(feature = "vega")]
        "vega" | "vega-lite" | "geojson" | "topojson" => vega::render(kind, s),
        _ => Err(RenderError::Failed(format!(
            "unknown render engine '{kind}'"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_resource_filter_avoids_common_false_positives() {
        assert!(
            check_external_resources(
                "graphviz",
                r#"digraph { a[label="Docker Image"] -> b[label="src/main.rs"] }"#
            )
            .is_ok()
        );
        assert!(
            check_external_resources("d2", "owner: \"ops@example.com\"\nann: \"@Override\"")
                .is_ok()
        );
        assert!(
            check_external_resources(
                "plantuml",
                "@startuml\nA -> B: 99% SLA\nnote right: https://api.example.com\n@enduml"
            )
            .is_ok()
        );
        assert!(
            check_external_resources(
                "mermaid",
                "flowchart LR\nA[Click button] --> B[POST https://api.example.com]"
            )
            .is_ok()
        );
    }

    #[test]
    fn external_resource_filter_blocks_real_vectors() {
        assert!(matches!(
            check_external_resources(
                "graphviz",
                r#"digraph { a[image="https://example.org/x.png"] }"#
            ),
            Err(RenderError::ExternalResourceBlocked(_))
        ));
        assert!(matches!(
            check_external_resources("d2", "a.icon: https://example.org/x.png"),
            Err(RenderError::ExternalResourceBlocked(_))
        ));
        assert!(matches!(
            check_external_resources("d2", "...@other.d2"),
            Err(RenderError::ExternalResourceBlocked(_))
        ));
        assert!(matches!(
            check_external_resources("plantuml", "!includeurl https://example.org/a.puml\nA -> B"),
            Err(RenderError::ExternalResourceBlocked(_))
        ));
        assert!(matches!(
            check_external_resources("plantuml", "A -> B: %getenv(\"SECRET\")"),
            Err(RenderError::ExternalResourceBlocked(_))
        ));
        assert!(matches!(
            check_external_resources(
                "mermaid",
                "flowchart LR\nA@{ img: \"https://example.org/x.png\" } --> B"
            ),
            Err(RenderError::ExternalResourceBlocked(_))
        ));
        assert!(matches!(
            check_external_resources(
                "mermaid",
                "flowchart LR\nA --> B\nclick A \"https://example.org\""
            ),
            Err(RenderError::ExternalResourceBlocked(_))
        ));
    }
}
