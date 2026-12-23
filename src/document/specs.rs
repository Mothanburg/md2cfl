//! Opt-in upstream corpus audit. See scripts/test-specs.sh.
use super::Document;
use comrak::{Options, markdown_to_html};
use scraper::{Html, Selector};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

#[derive(Deserialize)]
struct Case {
    example: usize,
    markdown: String,
    html: String,
}

fn gfm_examples(html: &str) -> Vec<Case> {
    let doc = Html::parse_document(html);
    let examples = Selector::parse("div.example").unwrap();
    let input = Selector::parse("pre > code.language-markdown").unwrap();
    let expected = Selector::parse("pre > code.language-html").unwrap();
    doc.select(&examples)
        .map(|e| {
            let extract = |selector: &Selector| {
                let mut matches = e.select(selector);
                // The published spec shows tabs as arrows and wraps visible spaces in spans.
                let s = matches
                    .next()
                    .unwrap()
                    .text()
                    .collect::<String>()
                    .replace('→', "\t");
                assert!(matches.next().is_none());
                s
            };
            Case {
                example: e
                    .attr("id")
                    .unwrap()
                    .strip_prefix("example-")
                    .unwrap()
                    .parse()
                    .unwrap(),
                markdown: extract(&input),
                html: extract(&expected),
            }
        })
        .collect()
}

fn compare(expected: &str, actual: String) -> Value {
    if expected == actual {
        return json!({"exact":true,"dom":true});
    }
    let dom = Html::parse_fragment(expected).html() == Html::parse_fragment(&actual).html();
    json!({"exact":false,"dom":dom,"actual":actual})
}

fn run_isolated(bin: &Path, dir: &Path, args: &[&str]) -> std::process::Output {
    let mut cmd = Command::new(bin);
    cmd.current_dir(dir).env_clear().args(args);
    #[cfg(windows)]
    for var in ["SYSTEMROOT", "TEMP", "TMP"] {
        if let Some(val) = std::env::var_os(var) {
            cmd.env(var, val);
        }
    }
    cmd.output().unwrap()
}

fn run_cli(bin: &Path, dir: &Path, case: &Case) -> Value {
    fs::create_dir(dir).unwrap();
    fs::write(dir.join("input.md"), &case.markdown).unwrap();
    let out = run_isolated(bin, dir, &["convert", "input.md", "--json"]);
    let report: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    let page = dir.join("input.confluence");
    let xhtml = fs::read_to_string(page.join("page.storage.xhtml")).unwrap_or_default();
    let wrapped = format!(r#"<root xmlns:ac="ac" xmlns:ri="ri">{xhtml}</root>"#);
    let valid = roxmltree::Document::parse(&wrapped).is_ok_and(|xml| {
        let refs = xml
            .descendants()
            .filter(|n| n.has_tag_name(("ri", "attachment")));
        !xhtml.is_empty()
            && refs.into_iter().all(|n| {
                n.attribute(("ri", "filename"))
                    .is_some_and(|name| page.join("attachments").join(name).is_file())
            })
    });
    // Use a fresh destination so a rejected publication cannot pass by
    // leaving the ordinary run's output in place.
    let strict = run_isolated(
        bin,
        dir,
        &["convert", "input.md", "--strict", "--json", "-o", "strict"],
    );
    let second: Value = serde_json::from_slice(&strict.stdout).unwrap_or(Value::Null);
    let strict_ok = second["diagnostics"] == report["diagnostics"]
        && if report["summary"]["warnings"] == 0 {
            strict.status.success()
                && second["status"] == "success"
                && fs::read_to_string(dir.join("strict/page.storage.xhtml"))
                    .is_ok_and(|page| page == xhtml)
        } else {
            strict.status.code() == Some(1)
                && second["status"] == "failed"
                && second["output"].is_null()
                && !dir.join("strict").exists()
        };
    let ok = out.status.success() && valid && report["summary"]["errors"] == 0 && strict_ok;
    if !ok {
        return json!({"ok":false,"report":report,"strict":second,"stderr":String::from_utf8_lossy(&out.stderr),
            "strict_stderr":String::from_utf8_lossy(&strict.stderr),"xhtml":xhtml});
    }
    json!({"ok":true,"strict_published":strict.status.success(),"diagnostics":report["diagnostics"]})
}

fn audit(name: &str, cases: Vec<Case>, expected_count: usize, bin: &Path) -> Value {
    assert_eq!(cases.len(), expected_count);
    let tmp = tempfile::tempdir().unwrap();
    let mut spec = Options::default();
    // Official examples include raw HTML. This output is compared as data only.
    spec.render.r#unsafe = true;
    if name == "gfm" {
        spec.extension.autolink = true;
        spec.extension.strikethrough = true;
        spec.extension.table = true;
        spec.extension.tasklist = true;
        // Comrak 1.0 removed the legacy `tagfilter` option (comrak#845);
        // md2cfl relies on DOM sanitization in `storage.rs` instead.
    }
    let mut product = Document::options();
    // Omit application-only metadata in the secondary HTML comparison.
    product.render.sourcepos = false;
    product.render.tasklist_classes = false;
    let mut results = Vec::new();
    for (index, case) in cases.into_iter().enumerate() {
        assert_eq!(
            case.example,
            index + 1,
            "{name}: missing or out-of-order example"
        );
        let standard = compare(&case.html, markdown_to_html(&case.markdown, &spec));
        let configured = compare(&case.html, markdown_to_html(&case.markdown, &product));
        let cli = run_cli(bin, &tmp.path().join(index.to_string()), &case);
        let mut row =
            json!({"id":case.example,"standard":standard,"configured":configured,"cli":cli});
        if row["standard"]["exact"] != true
            || row["configured"]["exact"] != true
            || row["cli"]["ok"] != true
        {
            row["markdown"] = case.markdown.into();
            row["expected"] = case.html.into();
        }
        results.push(row);
    }
    Value::Array(results)
}

#[test]
#[ignore = "downloads are explicit; run scripts/test-specs.sh"]
fn upstream_examples() {
    let path = Path::new("target/specs");
    let bin = Path::new("target/debug")
        .join(format!("md2cfl{}", std::env::consts::EXE_SUFFIX))
        .canonicalize()
        .unwrap();
    let commonmark: Vec<Case> =
        serde_json::from_slice(&fs::read(path.join("commonmark.json")).unwrap()).unwrap();
    let gfm = gfm_examples(&fs::read_to_string(path.join("gfm.html")).unwrap());
    let report = json!({
        "commonmark":audit("commonmark",commonmark,652,&bin),
        "gfm":audit("gfm",gfm,677,&bin),
    });
    fs::write(
        path.join("report.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    for suite in ["commonmark", "gfm"] {
        assert!(
            report[suite]
                .as_array()
                .unwrap()
                .iter()
                .all(|case| case["cli"]["ok"] == true),
            "{suite} conversion failure; see target/specs/report.json"
        );
    }
}
