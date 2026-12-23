use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tempfile::TempDir;

const BIN: &str = env!("CARGO_BIN_EXE_md2cfl");

fn create_dir_symlink(src: &Path, dst: &Path) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(src, dst).unwrap();
        true
    }
    #[cfg(windows)]
    {
        match std::os::windows::fs::symlink_dir(src, dst) {
            Ok(()) => true,
            Err(e)
                if e.raw_os_error() == Some(1314)
                    && std::env::var_os("GITHUB_ACTIONS").is_none() =>
            {
                eprintln!("skipping symlink assertion: Windows privilege not held ({e})");
                false
            }
            Err(e) => panic!("failed to create directory symlink: {e}"),
        }
    }
}

fn remove_dir_symlink(path: &Path) {
    #[cfg(unix)]
    fs::remove_file(path).unwrap();
    #[cfg(windows)]
    fs::remove_dir(path).unwrap();
}

struct Page {
    root: TempDir,
    input: PathBuf,
    out: PathBuf,
}

impl Page {
    fn new(text: &str) -> Self {
        let root = tempfile::tempdir().unwrap();
        let input = root.path().join("技术 方案.md");
        let out = input.with_extension("confluence");
        fs::write(&input, format!("\u{feff}{text}")).unwrap();
        Self { root, input, out }
    }

    fn run(&self, cmd: &str, options: &[&str], status: i32) -> Value {
        let result = Command::new(BIN)
            .env("PATH", "")
            .env("NO_PROXY", "*")
            .env("no_proxy", "*")
            .env_remove("HTTP_PROXY")
            .env_remove("HTTPS_PROXY")
            .env_remove("http_proxy")
            .env_remove("https_proxy")
            .arg(cmd)
            .arg(&self.input)
            .arg("--json")
            .args(options)
            .output()
            .unwrap();
        let json: Value = serde_json::from_slice(&result.stdout)
            .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&result.stderr)));
        assert_eq!(result.status.code(), Some(status), "{json}");
        assert_eq!(json["schema_version"], 1);
        assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(json["command"], cmd);
        assert_eq!(json["output"].is_null(), status != 0 || cmd == "check");
        assert_eq!(json["status"] == "failed", status != 0);
        assert_report_matches_schema(&json);
        json
    }

    fn strict(&self) -> Value {
        self.run("convert", &["--strict", "--scale", "1"], 0)
    }

    fn html(&self) -> String {
        let s = fs::read_to_string(self.out.join("page.storage.xhtml")).unwrap();
        assert!(!s.contains("xmlns:"));
        let xml = format!(r#"<root xmlns:ac="ac" xmlns:ri="ri">{s}</root>"#);
        let doc = roxmltree::Document::parse(&xml).unwrap();
        for n in doc
            .descendants()
            .filter(|n| n.has_tag_name(("ri", "attachment")))
        {
            assert!(
                self.out
                    .join("attachments")
                    .join(n.attribute(("ri", "filename")).unwrap())
                    .is_file()
            );
        }
        s
    }
}

fn assert_report_matches_schema(report: &Value) {
    let schema: Value =
        serde_json::from_str(include_str!("../schemas/report.v1.schema.json")).unwrap();
    let allowed_codes: HashSet<&str> = schema["$defs"]["diagnostic"]["properties"]["code"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    for key in schema["required"].as_array().unwrap() {
        assert!(
            report.get(key.as_str().unwrap()).is_some(),
            "missing report key {key}"
        );
    }
    for diag in report["diagnostics"].as_array().unwrap() {
        let code = diag["code"].as_str().unwrap();
        assert!(
            allowed_codes.contains(code),
            "undocumented diagnostic code: {code}"
        );
        assert!(matches!(
            diag["severity"].as_str(),
            Some("warning" | "error")
        ));
    }
}

#[test]
fn cli() {
    for args in [
        vec![],
        vec!["check", "a", "--strict"],
        vec!["check", "a", "-o", "out"],
        vec!["convert", "a", "--scale", "0"],
        vec!["convert", "a", "--jobs", "0"],
        vec!["convert", "a", "--theme", "blue"],
        vec!["plugins"],
    ] {
        let out = Command::new(BIN).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).is_ascii());
    }
    for args in [
        vec!["--help"],
        vec!["convert", "--help"],
        vec!["check", "--help"],
    ] {
        let out = Command::new(BIN).args(args).output().unwrap();
        let help = String::from_utf8(out.stdout).unwrap();
        assert!(help.contains("mermaid") && help.contains("Available renderers:"));
        assert!(help.is_ascii(), "CLI help must be English-only: {help}");
        assert_eq!(
            help.contains("Unavailable renderers:"),
            !cfg!(feature = "vega")
        );
    }
    assert_eq!(
        Command::new(BIN).arg("--version").output().unwrap().stdout,
        format!("md2cfl {}\n", env!("CARGO_PKG_VERSION")).as_bytes()
    );
    let p = Page::new("");
    p.strict();
    assert!(p.html().contains("<p>"));
    fs::write(&p.input, [255]).unwrap();
    assert_eq!(
        p.run("convert", &[], 1)["diagnostics"][0]["code"],
        "INPUT_INVALID"
    );
}

#[test]
fn engines_subcommand_and_schemas() {
    let out = Command::new(BIN)
        .args(["engines", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    let schema: Value =
        serde_json::from_str(include_str!("../schemas/engines.v1.schema.json")).unwrap();
    for key in schema["required"].as_array().unwrap() {
        assert!(json.get(key.as_str().unwrap()).is_some());
    }
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
    let engines = json["engines"].as_array().unwrap();
    assert_eq!(engines.len(), 13);
    let available = engines.iter().filter(|e| e["available"] == true).count();
    assert_eq!(available, if cfg!(feature = "vega") { 13 } else { 9 });

    let plain = Command::new(BIN).arg("engines").output().unwrap();
    assert!(plain.status.success());
    let text = String::from_utf8(plain.stdout).unwrap();
    assert!(text.contains("mermaid") && text.contains("plantuml"));

    // Verify manifest JSON conforms to schemas/manifest.v1.schema.json
    let p = Page::new("# Manifest Check");
    p.strict();
    let manifest: Value =
        serde_json::from_slice(&fs::read(p.out.join(".md2cfl.json")).unwrap()).unwrap();
    let mschema: Value =
        serde_json::from_str(include_str!("../schemas/manifest.v1.schema.json")).unwrap();
    for key in mschema["required"].as_array().unwrap() {
        assert!(manifest.get(key.as_str().unwrap()).is_some());
    }
    assert_eq!(manifest["generator"], "md2cfl");
}

#[test]
fn markdown() {
    for (fixture, expected) in [
        (
            include_str!("fixtures/markup.md"),
            &[
                "<strong>内层</strong>",
                "<del>旧</del>",
                "a | b",
                "text-align: right;",
                "<ol start=\"3\">",
                "<li>end</li>",
                "a(b)?c=1&amp;d=2",
            ][..],
        ),
        (
            include_str!("fixtures/anchors_footnotes_and_html.md"),
            &[
                "标题-x-1",
                "fnref-n",
                "fn-n",
                "<code>Esc</code>",
                "<strong>保留</strong>",
                "注释 &amp; 内容",
            ],
        ),
        (
            include_str!("fixtures/tasks_and_alerts.md"),
            &[
                "<ac:task-status>complete",
                "<ac:task-status>incomplete",
                "<ul><li>ordinary",
                "ac:name=\"warning\"",
                "<p>当心</p>",
            ],
        ),
        (
            include_str!("fixtures/opaque_code_and_xml.md"),
            &[
                "![](missing) $x$",
                "<code>$x$</code>",
                "**hello**",
                "]]]]><![CDATA[>",
            ],
        ),
        (
            "<h2 id=\"chosen\">标题</h2>\n\n[go](#标题)\n\n<div style=\"color:red\"><ac:foo>bad()</ac:foo></div>",
            &["ac:anchor=\"chosen\""],
        ),
    ] {
        let p = Page::new(fixture);
        p.strict();
        let html = p.html();
        for term in expected {
            assert!(html.contains(term), "missing {term} in {html}");
        }
        assert!(!html.contains("bad()") && !html.contains("color:red"));
    }
}

#[test]
fn yaml_frontmatter_and_unsafe_links() {
    let p = Page::new(
        "---\ntitle: RFC 42\nlabels:\n  - architecture\n---\n\n# Overview\n\n[click](javascript:alert(1))\n",
    );
    let r = p.run("convert", &[], 0);
    assert_eq!(r["summary"]["warnings"], 1, "{r}");
    assert_eq!(r["diagnostics"][0]["code"], "UNSAFE_LINK_BLOCKED");
    assert_eq!(r["diagnostics"][0]["line"], 9);
    let html = p.html();
    assert!(!html.contains("RFC 42") && !html.contains("javascript:"));
    assert!(html.contains("<h1>Overview</h1>") && html.contains("<p>click</p>"));
}

#[test]
fn long_document() {
    let p = Page::new(&include_str!("fixtures/markup.md").repeat(111));
    p.strict();
    let html = p.html();
    assert_eq!(html.matches("<table>").count(), 111);
    assert!(html.contains("标题-特殊字符-110"));
}

#[test]
fn diagnostics_and_check() {
    let p = Page::new("old content");
    p.strict();
    let old = p.html();
    fs::write(
        &p.input,
        "alpha\x01beta\n\n![](missing.png)\n\n[go](#missing)\n\n\\[\\badcommand{x}\\]\n\n\\[\\badcommand{x}\\]",
    )
    .unwrap();
    for cmd in ["check", "convert"] {
        let args = if cmd == "check" {
            &[][..]
        } else {
            &["--strict"][..]
        };
        let r = p.run(cmd, args, 1);
        assert_eq!(r["summary"]["warnings"], 5, "{r}");
        assert_eq!(r["diagnostics"][3]["line"], 7);
        assert_eq!(r["diagnostics"][4]["line"], 9);
        assert_eq!(old, p.html());
    }
    assert_eq!(p.run("convert", &[], 0)["status"], "success_with_warnings");
    assert!(p.html().contains("alpha\u{fffd}beta"));
}

#[test]
fn math() {
    let p = Page::new(include_str!("fixtures/formulas.md"));
    assert_eq!(p.strict()["summary"]["attachments"], 5);
    let html = p.html();
    assert_eq!(html.matches("<ac:image").count(), 6);
    assert_eq!(html.matches("ac:display=\"inline\"").count(), 2);
    let p = Page::new(include_str!("fixtures/math_fallback.md"));
    let r = p.run("convert", &[], 0);
    assert_eq!(r["summary"]["warnings"], 2);
    assert_eq!(r["summary"]["attachments"], 1);
    assert!(
        fs::read_to_string(p.out.join("originals/math_001.svg"))
            .unwrap()
            .contains("你好")
    );
}

#[test]
fn real_examples() {
    for (file, full, small) in [("example", 6, 6), ("diagrams", 15, 11)] {
        let mut p = Page::new("");
        p.input = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("examples/{file}.md"));
        let out = p.out.to_str().unwrap();
        let unavailable = !cfg!(feature = "vega") && file == "diagrams";
        if unavailable {
            p.run("convert", &["-o", out, "--strict", "--scale", "1"], 1);
            assert!(!p.out.exists());
        }
        let r = p.run("convert", &["-o", out, "--scale", "1"], 0);
        let n = if unavailable { small } else { full };
        assert_eq!(r["summary"]["attachments"], n, "{r}");
        assert_eq!(r["summary"]["warnings"], full - n);
        if file == "diagrams" {
            assert_eq!(r["summary"]["originals"], n);
        }
        for warning in r["diagnostics"].as_array().unwrap() {
            assert_eq!(warning["code"], "RENDERER_UNAVAILABLE");
        }
        for item in r["output"]["attachments"].as_array().unwrap() {
            image::image_dimensions(p.out.join(item.as_str().unwrap())).unwrap();
        }
        p.html();
    }
}

#[test]
fn diagram_labels_do_not_trigger_false_positives() {
    let p = Page::new(
        r#"```dot
digraph G {
  a [label="Docker Image"]
  b [label="src/main.rs"]
  a -> b
}
```

```d2
owner: "ops@example.com"
ann: "@Override"
owner -> ann
```

```plantuml
@startuml
Alice -> Bob: 99% SLA
note right: https://api.example.com/v1
@enduml
```

```mermaid
flowchart LR
  A[Click button] --> B[POST https://api.example.com]
```
"#,
    );
    let r = p.strict();
    assert_eq!(r["summary"]["attachments"], 4, "{r}");
    assert_eq!(r["summary"]["warnings"], 0, "{r}");
}

#[test]
fn render_failures() {
    for (s, count) in [
        (include_str!("fixtures/renderer_failure.md"), 15),
        (include_str!("fixtures/block_resources.md"), 10),
    ] {
        let p = Page::new(s);
        let r = p.run("convert", &["--scale", "1"], 0);
        assert_eq!(r["summary"]["warnings"], count, "{r}");
        assert_eq!(r["summary"]["attachments"], 0);
        assert_eq!(p.html().matches("<ac:plain-text-body>").count(), count);
        if count == 10 {
            for d in r["diagnostics"].as_array().unwrap() {
                assert!(matches!(
                    d["code"].as_str(),
                    Some("EXTERNAL_RESOURCE_BLOCKED" | "RENDERER_UNAVAILABLE")
                ));
            }
        }
    }
}

#[test]
fn themes_and_aliases() {
    let p = Page::new(include_str!("fixtures/mermaid.md"));
    let mut themes = HashSet::new();
    for theme in ["default", "neutral", "forest", "dark"] {
        let r = p.run(
            "convert",
            &["--theme", theme, "--scale", "1", "--strict"],
            0,
        );
        assert_eq!(r["summary"]["attachments"], 4, "{r}");
        assert_eq!(p.html().matches("<ac:image").count(), 5);
        themes.insert(fs::read_to_string(p.out.join("originals/mermaid_001.svg")).unwrap());
    }
    assert_eq!(themes.len(), 4);
    let img = image::open(p.out.join("attachments/mermaid_001.png"))
        .unwrap()
        .to_rgb8();
    assert_eq!(img.get_pixel(0, 0).0, [31, 32, 32]);
}

#[test]
fn paths_and_bitmap_formats() {
    let p = Page::new(
        "![图][a] ![](b/图%201.png) <img src=\"图 1.png\" width=\"42\">\n\n[doc](other.md) [report](报告.pdf)\n\n[a]: 图%201.png \"示例\"",
    );
    let root = p.root.path();
    fs::create_dir(root.join("b")).unwrap();
    let image = image::RgbImage::from_pixel(12, 6, image::Rgb([45, 120, 22]));
    image.save(root.join("图 1.png")).unwrap();
    image::RgbImage::new(12, 6)
        .save(root.join("b/图 1.png"))
        .unwrap();
    fs::write(root.join("other.md"), "doc").unwrap();
    fs::write(root.join("报告.pdf"), "pdf").unwrap();
    assert_eq!(p.strict()["summary"]["attachments"], 4);
    let html = p.html();
    assert!(
        html.contains("图_1_")
            && html.contains("ac:width=\"42\"")
            && html.contains("ac:title=\"示例\"")
    );
    for ext in ["png", "jpeg", "gif", "bmp", "tiff", "webp"] {
        let file = root.join(format!("raw.{ext}"));
        image.save(&file).unwrap();
        fs::write(
            &p.input,
            format!("![]({})", url::Url::from_file_path(&file).unwrap()),
        )
        .unwrap();
        p.strict();
        let dest = p.out.join("attachments");
        if matches!(ext, "png" | "jpeg" | "gif") {
            assert_eq!(
                fs::read(dest.join(file.file_name().unwrap())).unwrap(),
                fs::read(&file).unwrap()
            );
        } else {
            assert!(dest.join("raw.png").exists());
        }
    }
}

#[test]
fn asset_root_sandbox_and_opt_in() {
    let outer = tempfile::tempdir().unwrap();
    let secret = outer.path().join("secret.txt");
    fs::write(&secret, "top-secret").unwrap();
    let nested = outer.path().join("docs");
    fs::create_dir(&nested).unwrap();
    let input = nested.join("page.md");
    fs::write(&input, "[leak](../secret.txt)").unwrap();

    // Blocked by default
    let blocked = Command::new(BIN)
        .args(["convert", input.to_str().unwrap(), "--strict", "--json"])
        .output()
        .unwrap();
    assert_eq!(blocked.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&blocked.stdout).unwrap();
    assert_eq!(report["diagnostics"][0]["code"], "ASSET_OUTSIDE_ROOT");

    // Allowed when explicitly opted in
    let allowed = Command::new(BIN)
        .args([
            "convert",
            input.to_str().unwrap(),
            "--strict",
            "--allow-outside-root",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(allowed.status.code(), Some(0));
    let report: Value = serde_json::from_slice(&allowed.stdout).unwrap();
    assert_eq!(report["summary"]["attachments"], 1);
}

#[test]
fn svg_limits_and_originals() {
    let p = Page::new("![](pic.svg) ![](pic.svg)");
    let svg = r#"<svg width="100%" viewBox="0 0 30 15"><circle r="10"/></svg>"#;
    fs::write(p.root.path().join("pic.svg"), svg).unwrap();
    let r = p.run("convert", &["--strict"], 0);
    assert_eq!(r["summary"]["attachments"], 1);
    assert_eq!(
        fs::read_to_string(p.out.join("originals/pic.svg")).unwrap(),
        svg
    );
    assert_eq!(
        image::image_dimensions(p.out.join("attachments/pic.png")).unwrap(),
        (120, 60)
    );
    for (w, h) in [(12000, 120), (3000, 2500)] {
        fs::write(
            &p.input,
            format!(
                "```svg\n<svg width=\"{w}\" height=\"{h}\"><rect width=\"1000\" height=\"80\"/></svg>\n```"
            ),
        )
        .unwrap();
        p.run("convert", &["--strict"], 0);
        let (x, y) = image::image_dimensions(p.out.join("attachments/svg_001.png")).unwrap();
        assert!(x <= 8192 && y <= 8192 && x * y <= 32_000_000 && (x == 8192 || x * y > 31_900_000));
        assert!(p.html().contains(&format!("ac:width=\"{w}\"")));
    }
}

#[test]
fn publication() {
    let p = Page::new("[a](x.pdf)");
    let root = p.root.path();
    fs::write(root.join("x.pdf"), "pdf").unwrap();
    p.strict();
    let manual = p.out.join("notes");
    fs::write(&manual, "human").unwrap();
    let file = p.out.join("attachments/x.pdf");
    fs::write(&p.input, "replacement").unwrap();
    p.strict();
    assert!(!file.exists());
    fs::write(&file, "user").unwrap();
    fs::write(&p.input, "[a](x.pdf)").unwrap();
    assert_eq!(
        p.run("convert", &[], 1)["diagnostics"][0]["code"],
        "OUTPUT_CONFLICT"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "user");
    fs::remove_file(&file).unwrap();
    p.strict();
    fs::write(&file, "human").unwrap();
    p.run("convert", &[], 1);
    assert_eq!(fs::read_to_string(manual).unwrap(), "human");
    let manifest = p.out.join(".md2cfl.json");
    let mut m: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    assert_eq!(m["schema_version"], 1);
    assert_eq!(m["generator"], "md2cfl");
    m["files"]["../escape"] = Value::String("a".repeat(64));
    fs::write(manifest, m.to_string()).unwrap();
    assert_eq!(
        p.run("convert", &[], 1)["diagnostics"][0]["code"],
        "MANIFEST_INVALID"
    );
}

#[test]
fn ownership_and_conflict_guards() {
    let p = Page::new("old");
    fs::create_dir(&p.out).unwrap();
    if create_dir_symlink(p.root.path(), &p.out.join("originals")) {
        p.run("convert", &[], 1);
        remove_dir_symlink(&p.out.join("originals"));
    }
    p.strict();
    let other = Page::new("other");
    other.run("convert", &["-o", p.out.to_str().unwrap()], 1);
    fs::write(p.out.join("page.storage.xhtml"), "edited").unwrap();
    p.run("convert", &[], 1);
    assert_eq!(p.html(), "edited");
}

#[test]
fn remote_ssrf_cache_and_size_limit() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = server.local_addr().unwrap();
    let p = Page::new(&format!(
        "![](http://{host}/pic.svg) ![](http://{host}/pic.svg) ![](http://{host}/bad) ![](http://{host}/bad)"
    ));
    // Default keep policy leaves remote URLs intact without network calls
    p.strict();
    assert_eq!(p.html().matches("ri:url ").count(), 4);

    // Download to loopback is blocked by SSRF protection by default
    let ssrf = p.run("convert", &["--remote-images", "download"], 0);
    assert_eq!(ssrf["summary"]["warnings"], 4, "{ssrf}");
    assert!(
        ssrf["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["code"] == "EXTERNAL_RESOURCE_BLOCKED")
    );

    // With --allow-private-net, downloads succeed and cache duplicates
    let handle = std::thread::spawn(move || {
        for (status, len_override, data) in [
            (
                "200 OK",
                None,
                "<svg viewBox=\"0 0 50 30\"><circle r=\"10\"/></svg>",
            ),
            ("404 Not Found", None, "missing"),
            ("200 OK", Some(30_000_000usize), ""),
        ] {
            let (mut stream, _) = server.accept().unwrap();
            let mut buf = [0; 1024];
            let _ = stream.read(&mut buf).unwrap();
            let content_len = len_override.unwrap_or(data.len());
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {content_len}\r\nConnection: close\r\n\r\n{data}"
            )
            .unwrap();
        }
    });
    let r = p.run(
        "convert",
        &["--remote-images", "download", "--allow-private-net"],
        0,
    );
    assert_eq!(r["summary"]["warnings"], 2, "{r}");
    assert_eq!(r["summary"]["attachments"], 1);
    assert_eq!(p.html().matches("ri:url ").count(), 2);

    // Oversized Content-Length triggers ASSET_TOO_LARGE
    fs::write(&p.input, format!("![](http://{host}/huge.png)")).unwrap();
    let big = p.run(
        "convert",
        &["--remote-images", "download", "--allow-private-net"],
        0,
    );
    assert_eq!(big["diagnostics"][0]["code"], "ASSET_TOO_LARGE", "{big}");
    handle.join().unwrap();
}

#[test]
fn stdin_and_config_precedence() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("md2cfl.toml"),
        "theme = \"dark\"\nscale = 2\nstrict = true\n",
    )
    .unwrap();
    // Stdin check via '-'
    let mut child = Command::new(BIN)
        .current_dir(dir.path())
        .args(["check", "-", "--json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"# Hello Stdin\n\n$x + 1$\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["status"], "success");
    assert_eq!(report["summary"]["attachments"], 1);

    // Config sets theme=dark & strict=true; env overrides scale=1; CLI overrides theme=forest
    let md = dir.path().join("doc.md");
    fs::write(&md, "```mermaid\nflowchart LR\nA --> B\n```\n").unwrap();
    let out_dir = dir.path().join("custom_out");
    let run = Command::new(BIN)
        .current_dir(dir.path())
        .env("MD2CFL_SCALE", "1")
        .args([
            "convert",
            md.to_str().unwrap(),
            "-o",
            out_dir.to_str().unwrap(),
            "--theme",
            "forest",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(run.status.success());
    let img = image::open(out_dir.join("attachments/mermaid_001.png"))
        .unwrap()
        .to_rgb8();
    // Forest theme has white background (not dark [31, 32, 32])
    assert_eq!(img.get_pixel(0, 0).0, [255, 255, 255]);
}

#[test]
fn parallel_jobs_and_concurrent_sibling_publish() {
    let p = Page::new(include_str!("fixtures/formulas.md"));
    let out1 = p.root.path().join("seq");
    let out2 = p.root.path().join("par");
    p.run(
        "convert",
        &[
            "-o",
            out1.to_str().unwrap(),
            "--strict",
            "--scale",
            "1",
            "--jobs",
            "1",
        ],
        0,
    );
    p.run(
        "convert",
        &[
            "-o",
            out2.to_str().unwrap(),
            "--strict",
            "--scale",
            "1",
            "--jobs",
            "4",
        ],
        0,
    );
    assert_eq!(
        fs::read_to_string(out1.join("page.storage.xhtml")).unwrap(),
        fs::read_to_string(out2.join("page.storage.xhtml")).unwrap()
    );

    // Two concurrent md2cfl processes targeting sibling outputs in the same parent dir both succeed
    let root = tempfile::tempdir().unwrap();
    let a = root.path().join("a.md");
    let b = root.path().join("b.md");
    fs::write(&a, "# Doc A\n\n$a^2$").unwrap();
    fs::write(&b, "# Doc B\n\n$b^2$").unwrap();
    let mut ca = Command::new(BIN)
        .args(["convert", a.to_str().unwrap(), "--strict", "--scale", "1"])
        .spawn()
        .unwrap();
    let mut cb = Command::new(BIN)
        .args(["convert", b.to_str().unwrap(), "--strict", "--scale", "1"])
        .spawn()
        .unwrap();
    assert!(ca.wait().unwrap().success());
    assert!(cb.wait().unwrap().success());
    assert!(
        root.path()
            .join("a.confluence/page.storage.xhtml")
            .is_file()
    );
    assert!(
        root.path()
            .join("b.confluence/page.storage.xhtml")
            .is_file()
    );
}

#[test]
#[cfg(feature = "vega")]
fn point_maps() {
    let p = Page::new(include_str!("fixtures/points.md"));
    assert_eq!(p.strict()["summary"]["attachments"], 2);
}

#[test]
fn embedded_images_file_urls_and_aliases() {
    let p = Page::new("");
    let root = p.root.path();
    let folder = root.join("nested");
    fs::create_dir(&folder).unwrap();
    let file = root.join("report #1.pdf");
    fs::write(&file, b"pdf").unwrap();
    let local = url::Url::from_file_path(&file).unwrap();
    fs::write(
        &p.input,
        format!(
            "[a](nested/../report%20%231.pdf) [b]({local})\n\n<img src=\"data:image/svg+xml,%3Csvg%20viewBox%3D%270%200%2020%2010%27%3E%3Ccircle%20r%3D%275%27/%3E%3C/svg%3E\">"
        ),
    )
    .unwrap();
    assert_eq!(p.strict()["summary"]["attachments"], 2);
    let html = p.html();
    assert_eq!(html.matches("report__1.pdf").count(), 2);
    assert!(html.contains("ac:width=\"20\""));
}

#[test]
fn reject_unknown_manifest_and_symlinked_output() {
    let p = Page::new("before");
    p.strict();
    let manifest = p.out.join(".md2cfl.json");
    let mut m: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    m["schema_version"] = 2.into();
    fs::write(manifest, m.to_string()).unwrap();
    assert_eq!(
        p.run("convert", &[], 1)["diagnostics"][0]["code"],
        "MANIFEST_INVALID"
    );
    let link = p.root.path().join("link");
    if create_dir_symlink(&p.out, &link) {
        assert_eq!(
            p.run("convert", &["-o", link.to_str().unwrap()], 1)["diagnostics"][0]["code"],
            "OUTPUT_CONFLICT"
        );
    }
    assert!(p.html().contains("before"));
}

#[test]
fn code_opacity_and_ams() {
    let p = Page::new(
        r"inline `\(x\)` and `$x$`

    \[no\]

\begin{align*}
a &= b + c \\
d &= e
\end{align*}

$\int_0^1 x^2 dx$

$$\begin{pmatrix}1&2\\3&4\end{pmatrix}$$",
    );
    let r = p.strict();
    assert_eq!(r["summary"]["attachments"], 3);
    assert!(p.html().contains(r"<code>\(x\)</code>"));
}

fn verify_jumps(html: &str, expected: usize, links: usize) {
    let xml = format!(r#"<root xmlns:ac="ac" xmlns:ri="ri">{html}</root>"#);
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let mut ids = HashSet::new();
    for anchor in doc.descendants().filter(|n| {
        n.has_tag_name(("ac", "structured-macro")) && n.attribute(("ac", "name")) == Some("anchor")
    }) {
        let name = anchor.first_element_child().unwrap().text().unwrap();
        assert!(ids.insert(name), "ambiguous anchor {name}");
    }
    assert_eq!(ids.len(), expected);
    let mut count = 0;
    for target in doc
        .descendants()
        .filter_map(|n| n.attribute(("ac", "anchor")))
    {
        assert!(ids.contains(target), "dangling anchor {target}");
        count += 1;
    }
    assert_eq!(count, links);
}

#[test]
fn complex_handbook() {
    let mut p = Page::new("");
    p.input = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/complex.md");
    let missing = if cfg!(feature = "vega") { 0 } else { 4 };
    let report = p.run(
        "convert",
        &["-o", p.out.to_str().unwrap(), "--scale", "1"],
        0,
    );
    assert_eq!(report["summary"]["warnings"], missing, "{report}");
    assert_eq!(report["summary"]["attachments"], 28 - missing);
    assert_eq!(report["summary"]["originals"], 26 - missing);
    for d in report["diagnostics"].as_array().unwrap() {
        assert_eq!(d["code"], "RENDERER_UNAVAILABLE");
    }
    let html = p.html();
    verify_jumps(&html, 45, 46);
    for (token, count) in [
        ("<ac:task-status>", 8),
        ("<table>", 4),
        ("<ac:image", 32 - missing),
        ("<ri:attachment ", 35 - missing),
        ("ri:filename=\"topology.png\"", 5),
        ("<ri:url ", 1),
        ("<ac:plain-text-body>", 3 + missing),
        ("ac:name=\"expand\"", 1),
        ("ac:anchor=\"核对表-1\"", 4),
        ("ac:anchor=\"北仓 A\"", 1),
        ("ac:anchor=\"roll&amp;back\"", 2),
        ("ac:anchor=\"fnref-租约-2\"", 1),
        ("ac:anchor=\"fn-采样\"", 2),
        ("ac:anchor=\"data-v2\"", 3),
        ("ri:filename=\"math_002.png\"", 2),
    ] {
        assert_eq!(html.matches(token).count(), count as usize, "{token}");
    }
    for term in [
        "审计结论可见",
        "<th rowspan=\"2\">",
        "<th colspan=\"2\">",
        "<code>Ctrl</code>",
        "<h6>最后一次读回</h6>",
        "<a href=\"#never-resolve\">伪跳转</a>",
        "<![CDATA[库存 < 3 & 异常",
    ] {
        assert!(html.contains(term), "missing {term}");
    }
    for term in [
        "forbidden",
        "display:none",
        "ac:anchor=\"never-resolve\"",
        "ac:name=\"untrusted\"",
        "ri:filename=\"never-open.png\"",
        "data-md2cfl-block",
    ] {
        assert!(!html.contains(term), "unexpected {term}");
    }
    let svg = fs::read_to_string(p.out.join("originals/math_005.svg")).unwrap();
    let tree = roxmltree::Document::parse(&svg).unwrap();
    let source = tree
        .descendants()
        .find(|n| n.tag_name().name() == "source")
        .unwrap();
    assert_eq!(source.text(), Some(r"R = \frac{S}{N} > 0.995"));
    for item in report["output"]["originals"].as_array().unwrap() {
        let path = p.out.join(item.as_str().unwrap());
        let original = fs::read_to_string(&path).unwrap();
        assert_eq!(
            roxmltree::Document::parse(&original)
                .unwrap()
                .root_element()
                .tag_name()
                .name(),
            "svg"
        );
        let image = p
            .out
            .join("attachments")
            .join(path.file_name().unwrap())
            .with_extension("png");
        image::image_dimensions(image).unwrap();
    }
}

#[test]
fn mixed_escapes_and_broken_references() {
    let p = Page::new(
        r"\(\) \[\\\] [a](https://example.invalid/a\(b\))

`\(?` 真公式 \(x + 1\)

> > \[
> > y > x
> > \]",
    );
    let r = p.strict();
    assert_eq!(r["summary"]["attachments"], 2);
    let old = p.html();
    assert!(old.contains("https://example.invalid/a(b)"));
    assert!(old.contains(r"() [\]"));
    fs::write(
        &p.input,
        concat!(
            "<a id=\"dup\"></a>\n\n<a name=\"dup\"></a>\n\n",
            "[坏跳转](#missing)\n\n",
            "```mermaid\nflowchart LR\nA-->\n```\n\n",
            "```mermaid\nflowchart LR\nA-->\n```\n\n",
            "![遗漏](missing.png)\n"
        ),
    )
    .unwrap();
    for (cmd, args) in [("check", &[][..]), ("convert", &["--strict"][..])] {
        let r = p.run(cmd, args, 1);
        let warnings = r["diagnostics"].as_array().unwrap();
        assert_eq!(warnings.len(), 5, "{r}");
        for (code, line) in [
            ("ANCHOR_DUPLICATE", 3),
            ("ANCHOR_NOT_FOUND", 5),
            ("RENDER_FAILED", 7),
            ("RENDER_FAILED", 12),
            ("ASSET_NOT_FOUND", 17),
        ] {
            assert!(
                warnings
                    .iter()
                    .any(|d| d["code"] == code && d["line"] == line),
                "{r}"
            );
        }
        assert_eq!(p.html(), old);
    }
}

#[test]
fn interlinked_recovery_log() {
    use std::fmt::Write as _;
    const N: usize = 512;
    let mut src = String::from("# 交接索引\n\n");
    for i in 0..N {
        let previous = (i + N - 1) % N;
        let next = (i + 1) % N;
        let slug = if i == 0 {
            "交接".into()
        } else {
            format!("交接-{i}")
        };
        writeln!(
            src,
            r##"<a id="batch-{i}"></a>

## 交接

[上一批](#batch-{previous}) · <a href="#batch-{next}"><strong>下一批</strong></a> · [本批](#{slug})

> [!NOTE]
> 批次 {i}，应核对 {n} 条记录。
>
> - [x] 已读取
> - [ ] [回到索引](#交接索引)

|批号|校验|附注|
|---|---:|---|
|{i}|`v{i} \| v{next}`|<a href="#batch-{previous}">复查</a>|

```text
<a href="#missing-{i}">不跳转</a> \[inert\] ]]>
```
"##,
            n = (i * 37) % 101
        )
        .unwrap();
    }
    let p = Page::new(&src);
    let r = p.strict();
    assert_eq!(r["summary"]["attachments"], 0);
    let html = p.html();
    verify_jumps(&html, 1 + N * 2, N * 5);
    for (token, n) in [
        ("<table>", N),
        ("<ac:task-status>", N * 2),
        ("<ac:plain-text-body>", N),
    ] {
        assert_eq!(html.matches(token).count(), n);
    }
}
