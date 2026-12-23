//! Embedded QuickJS runtime for Vega, Vega-Lite, GeoJSON, and TopoJSON rendering.

use super::{RenderError, RenderResult};
use rquickjs::{CatchResultExt, Context, Function, Promise, Runtime};
use serde_json::{Value, json};

fn external(v: &Value) -> bool {
    match v {
        Value::Array(a) => a.iter().any(external),
        Value::Object(m) => m.iter().any(|(k, v)| {
            matches!(
                k.as_str(),
                "url" | "href" | "__proto__" | "constructor" | "prototype"
            ) || (matches!(k.as_str(), "mark" | "type") && v == "image")
                || external(v)
        }),
        _ => false,
    }
}

fn single_point(geometry: &Value) -> bool {
    match geometry["type"].as_str() {
        Some("Point") => true,
        Some("MultiPoint") => geometry["coordinates"]
            .as_array()
            .is_some_and(|a| a.len() == 1),
        Some("GeometryCollection") => geometry["geometries"]
            .as_array()
            .is_some_and(|a| a.len() == 1 && single_point(&a[0])),
        _ => false,
    }
}

fn map(kind: &str, mut v: Value) -> RenderResult<Value> {
    let (data, single) = if kind == "geojson" {
        let features = match v["type"].as_str() {
            Some("FeatureCollection") => v["features"].clone(),
            Some("Feature") => json!([v]),
            _ => json!([{"type":"Feature","geometry":v,"properties":{}}]),
        };
        let a = features
            .as_array()
            .filter(|a| !a.is_empty())
            .ok_or_else(|| RenderError::Failed("GeoJSON contains no features".into()))?;
        if !a.iter().all(|f| f["geometry"]["type"].is_string()) {
            return Err(RenderError::Failed(
                "GeoJSON feature is missing geometry.type".into(),
            ));
        }
        let single = a.len() == 1 && single_point(&a[0]["geometry"]);
        (json!({"values":features}), single)
    } else {
        if v["type"] != "Topology" || !v["arcs"].is_array() {
            return Err(RenderError::Failed("invalid TopoJSON topology".into()));
        }
        let objects = v["objects"]
            .as_object_mut()
            .filter(|m| !m.is_empty())
            .ok_or_else(|| RenderError::Failed("TopoJSON contains no objects".into()))?;
        let shapes = std::mem::take(objects).into_values().collect::<Vec<_>>();
        let single = shapes.len() == 1 && single_point(&shapes[0]);
        objects.insert(
            "map".into(),
            json!({"type":"GeometryCollection","geometries":shapes}),
        );
        (
            json!({"values":v,"format":{"type":"topojson","feature":"map"}}),
            single,
        )
    };
    let projection = if single {
        json!({"type":"mercator","scale":65,"translate":[240,160]})
    } else {
        json!({"type":"mercator"})
    };
    Ok(json!({
        "data": data,
        "mark": {"type": "geoshape", "fill": "#458cbc", "stroke": "#163956"},
        "projection": projection,
        "width": 480,
        "height": 320
    }))
}

pub fn render(kind: &str, s: &str) -> RenderResult<String> {
    let mut spec: Value =
        serde_json::from_str(s).map_err(|e| RenderError::Failed(format!("invalid JSON: {e}")))?;
    if external(&spec) {
        return Err(RenderError::ExternalResourceBlocked(
            "external URLs, image marks, or prototype keys are blocked in Vega specs".into(),
        ));
    }
    if matches!(kind, "geojson" | "topojson") {
        spec = map(kind, spec)?;
    }
    let rt = Runtime::new().map_err(|e| RenderError::Failed(e.to_string()))?;
    rt.set_memory_limit(256 << 20);
    rt.set_max_stack_size(4 << 20);
    Context::full(&rt)
        .map_err(|e| RenderError::Failed(e.to_string()))?
        .with(|ctx| {
            let result = (|| -> rquickjs::Result<String> {
                let globals = ctx.globals();
                globals.set(
                    "measure",
                    Function::new(ctx.clone(), |s: String, n: f64| super::width(&s, n))?,
                )?;
                globals.set("input", spec.to_string())?;
                globals.set("lite", kind != "vega")?;
                ctx.eval::<(), _>(include_str!("../../assets/vega/vega.min.js"))?;
                if kind != "vega" {
                    // Vega-Lite clones JSON specs with this browser primitive.
                    ctx.eval::<(), _>(
                        "globalThis.structuredClone = x => x === undefined ? x : JSON.parse(JSON.stringify(x));",
                    )?;
                    ctx.eval::<(), _>(include_str!("../../assets/vega/vega-lite.min.js"))?;
                }
                ctx.eval::<Promise, _>(RENDER)?.finish()
            })();
            result.catch(&ctx).map_err(|e| {
                let msg = e
                    .to_string()
                    .lines()
                    .next()
                    .unwrap_or("Vega render failed")
                    .to_owned();
                if msg.contains("EXTERNAL_RESOURCE_BLOCKED") {
                    RenderError::ExternalResourceBlocked(
                        "external resource loader blocked inside Vega runtime".into(),
                    )
                } else {
                    RenderError::Failed(msg)
                }
            })
        })
}

// The host only provides a text measurement function. No filesystem, timers,
// module loader or network functions are installed in the QuickJS context.
const RENDER: &str = r#"
(async function () {
    vega.textMetrics.width = (item, text) =>
        measure(String(text ?? item.text ?? ''), Number(item.fontSize) || 11);
    const raw = JSON.parse(input);
    const spec = lite ? vegaLite.compile(raw).spec : raw;
    const deny = async () => { throw Error('EXTERNAL_RESOURCE_BLOCKED') };
    const view = new vega.View(vega.parse(spec), {
        renderer: 'none',
        loader: {load: deny, sanitize: deny}
    });
    return await view.toSVG();
})()"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_blocks_urls_prototype_pollution_and_image_marks() {
        assert!(external(
            &json!({"data": {"url": "https://example.org/a.json"}})
        ));
        assert!(external(&json!({"__proto__": {"polluted": true}})));
        assert!(external(&json!({"mark": "image"})));
        assert!(!external(
            &json!({"mark": "bar", "data": {"values": [{"x": 1}]}})
        ));
    }
}
