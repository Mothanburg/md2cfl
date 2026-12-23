//! Built-in rendering engine registry and target platform metadata.

use serde::Serialize;

const VEGA: bool = cfg!(feature = "vega");

/// Metadata describing a built-in fenced-block rendering engine.
#[derive(Serialize)]
pub struct Engine {
    pub kind: &'static str,
    pub aliases: &'static [&'static str],
    pub available: bool,
}

const fn engine(kind: &'static str, aliases: &'static [&'static str], available: bool) -> Engine {
    Engine {
        kind,
        aliases,
        available,
    }
}

const ENGINES: &[Engine] = &[
    engine("mermaid", &["mmd"], true),
    engine("math", &["tex", "latex"], true),
    engine("graphviz", &["dot"], true),
    engine("d2", &[], true),
    engine("wavedrom", &[], true),
    engine("svg", &[], true),
    engine("aafigure", &["svgbob"], true),
    engine("markmap", &[], true),
    engine("plantuml", &["puml"], true),
    engine("vega", &[], VEGA),
    engine("vega-lite", &["vegalite"], VEGA),
    engine("geojson", &[], VEGA),
    engine("topojson", &[], VEGA),
];

/// Return the dynamic target triple descriptor for the current build.
pub fn platform_id() -> String {
    let env = if cfg!(target_env = "musl") {
        "musl"
    } else if cfg!(target_env = "gnu") {
        "gnu"
    } else if cfg!(target_env = "msvc") {
        "msvc"
    } else {
        "native"
    };
    format!("{}-{}-{env}", std::env::consts::OS, std::env::consts::ARCH)
}

/// Look up an engine by primary name or case-insensitive alias.
pub fn lookup(info: &str) -> Option<&'static Engine> {
    let token = info.split_whitespace().next()?.to_ascii_lowercase();
    ENGINES
        .iter()
        .find(|e| e.kind == token || e.aliases.contains(&token.as_str()))
}

/// Render human-readable engine availability summary appended to `--help`.
pub fn help() -> String {
    let list = |available| {
        ENGINES
            .iter()
            .filter(|e| e.available == available)
            .map(|e| e.kind)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut text = format!(
        "Build target: {}\nAvailable renderers: {}",
        platform_id(),
        list(true)
    );
    if !VEGA {
        text.push_str(&format!(
            "\nUnavailable renderers: {}\nUse a full build (compiled with the `vega` feature) for complete engine support.",
            list(false)
        ));
    }
    text
}

#[derive(Serialize)]
struct EnginesReport {
    schema_version: u32,
    version: &'static str,
    platform: String,
    engines: &'static [Engine],
}

/// Print built-in engines in JSON or plain-text table format.
pub fn print_engines(json: bool) {
    if json {
        let report = EnginesReport {
            schema_version: 1,
            version: env!("CARGO_PKG_VERSION"),
            platform: platform_id(),
            engines: ENGINES,
        };
        println!(
            "{}",
            serde_json::to_string(&report).expect("engines report must serialize to JSON")
        );
        return;
    }
    println!("md2cfl {} ({})", env!("CARGO_PKG_VERSION"), platform_id());
    for e in ENGINES {
        let status = if e.available {
            "available"
        } else {
            "unavailable"
        };
        if e.aliases.is_empty() {
            println!("  {:<12} [{}]", e.kind, status);
        } else {
            println!(
                "  {:<12} [{}] aliases: {}",
                e.kind,
                status,
                e.aliases.join(", ")
            );
        }
    }
}
