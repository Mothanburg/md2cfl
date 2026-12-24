//! Asset resolution, sandboxing, SSRF-safe remote download, deduplication,
//! and optional parallel pre-rendering of diagram/math blocks.

use crate::{
    cli::Common,
    diagnostics::Issue,
    document::Block,
    render::{self, Engine, worker::RenderedAsset},
};
use image::{ImageFormat, ImageReader};
use percent_encoding::percent_decode_str;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::{Cursor, Read},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
use url::Url;

/// Compute lowercase hex SHA-256 digest.
pub fn digest(data: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(64);
    for byte in Sha256::digest(data) {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Return true if `s` is an `http://` or `https://` URL.
pub fn remote(s: &str) -> bool {
    matches!(Url::parse(s), Ok(url) if matches!(url.scheme(), "http" | "https"))
}

/// Resolved image or attachment resource ready for Storage XHTML emission.
#[derive(Clone)]
pub struct Resource {
    pub name: String,
    pub size: Option<(u32, u32)>,
    pub remote: bool,
}

impl Resource {
    pub fn url(s: &str) -> Self {
        Self {
            name: s.into(),
            size: None,
            remote: true,
        }
    }
}

type Resolved = Result<Resource, Issue>;

/// Tracks in-memory attachments, SVG originals, caches, and security policies.
#[derive(Default)]
pub struct Assets {
    base: PathBuf,
    canonical_root: Option<PathBuf>,
    theme: String,
    scale: u32,
    download: bool,
    allow_outside_root: bool,
    allow_private_net: bool,
    counter: HashMap<String, usize>,
    pre_rendered: HashMap<String, Result<RenderedAsset, Issue>>,
    resolved: HashMap<String, Resolved>,
    names: HashSet<String>,
    by_digest: HashMap<String, String>,
    pub files: BTreeMap<String, Vec<u8>>,
}

impl Assets {
    pub fn new(args: &Common) -> Self {
        let base = if args.input == Path::new("-") {
            PathBuf::from(".")
        } else {
            let parent = args.input.parent().unwrap_or(Path::new("."));
            if parent.as_os_str().is_empty() {
                PathBuf::from(".")
            } else {
                parent.to_owned()
            }
        };
        let canonical_root = base.canonicalize().ok();
        Self {
            base,
            canonical_root,
            theme: args.theme.clone(),
            scale: args.scale,
            download: args.remote_images == "download",
            allow_outside_root: args.allow_outside_root,
            allow_private_net: args.allow_private_net,
            ..Default::default()
        }
    }

    /// Pre-render unique diagram and math blocks in parallel when `jobs > 1`.
    ///
    /// Actual numbering, deduplication, and diagnostic reporting still occur in
    /// deterministic document order during [`crate::storage::convert`].
    pub fn prerender(&mut self, blocks: &[Block], jobs: usize) {
        if jobs <= 1 {
            return;
        }
        let mut unique = Vec::new();
        let mut seen = HashSet::new();
        for block in blocks {
            let Some(engine) = render::lookup(&block.info) else {
                continue;
            };
            if !engine.available {
                continue;
            }
            let normalized = if engine.kind == "math" {
                block.source.trim()
            } else {
                block.source.as_str()
            };
            let key = format!("render:{}:{}", engine.kind, digest(normalized.as_bytes()));
            if seen.insert(key.clone()) {
                unique.push((key, engine.kind, normalized.to_owned()));
            }
        }
        if unique.len() <= 1 {
            return;
        }
        let workers = jobs.min(unique.len());
        let next = AtomicUsize::new(0);
        let theme = &self.theme;
        let scale = self.scale;
        let results: Vec<Vec<(String, Result<RenderedAsset, Issue>)>> = std::thread::scope(|s| {
            let mut handles = Vec::with_capacity(workers);
            for _ in 0..workers {
                handles.push(s.spawn(|| {
                    let mut local = Vec::new();
                    loop {
                        let idx = next.fetch_add(1, Ordering::Relaxed);
                        let Some((key, kind, source)) = unique.get(idx) else {
                            break;
                        };
                        let res = render::worker::run(kind, source, theme, scale);
                        local.push((key.clone(), res));
                    }
                    local
                }));
            }
            handles
                .into_iter()
                .map(|h| h.join().expect("render worker thread panicked"))
                .collect()
        });
        for batch in results {
            for (key, res) in batch {
                self.pre_rendered.insert(key, res);
            }
        }
    }

    fn is_windows_reserved(stem: &str) -> bool {
        let upper = stem.to_ascii_uppercase();
        matches!(
            upper.as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        )
    }

    fn sanitize_name(name: &str) -> String {
        let cleaned: String = name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let trimmed = cleaned.trim_matches('.');
        if trimmed.is_empty() {
            return "file".into();
        }
        let stem = trimmed.split('.').next().unwrap_or("");
        if Self::is_windows_reserved(stem) {
            format!("_{trimmed}")
        } else {
            trimmed.to_owned()
        }
    }

    fn add(&mut self, folder: &str, name: &str, data: Vec<u8>) -> String {
        let hash = digest(&data);
        let key = format!("{folder}/{hash}");
        if let Some(existing) = self.by_digest.get(&key) {
            return existing.clone();
        }
        let sanitized = Self::sanitize_name(name);
        let path = Path::new(&sanitized);
        let stem = path
            .file_stem()
            .expect("sanitized filename must have a stem")
            .to_string_lossy();
        let ext = path
            .extension()
            .map(|v| format!(".{}", v.to_string_lossy()))
            .unwrap_or_default();
        let mut candidate = sanitized.clone();
        let mut n = 0;
        while !self
            .names
            .insert(format!("{folder}/{}", candidate.to_lowercase()))
        {
            let suffix = if n == 0 {
                String::new()
            } else {
                format!("_{n}")
            };
            candidate = format!("{stem}_{}{suffix}{ext}", &hash[..8]);
            n += 1;
        }
        self.by_digest.insert(key, candidate.clone());
        self.files.insert(format!("{folder}/{candidate}"), data);
        candidate
    }

    /// Store a rendered PNG attachment and its matching SVG original using a
    /// synchronized stem when name collisions occur.
    fn add_rendered_pair(&mut self, base: &str, png: Vec<u8>, svg: Vec<u8>) -> String {
        let png_hash = digest(&png);
        let svg_hash = digest(&svg);
        let png_key = format!("attachments/{png_hash}");
        let svg_key = format!("originals/{svg_hash}");
        if let Some(existing_png) = self.by_digest.get(&png_key).cloned() {
            if !self.by_digest.contains_key(&svg_key) {
                let stem = Path::new(&existing_png)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "diagram".into());
                self.add("originals", &format!("{stem}.svg"), svg);
            }
            return existing_png;
        }
        let clean_base = Self::sanitize_name(base);
        let mut stem = clean_base.clone();
        let mut n = 0;
        loop {
            let png_lower = format!("attachments/{}.png", stem.to_lowercase());
            let svg_lower = format!("originals/{}.svg", stem.to_lowercase());
            if !self.names.contains(&png_lower) && !self.names.contains(&svg_lower) {
                self.names.insert(png_lower);
                self.names.insert(svg_lower);
                break;
            }
            let suffix = if n == 0 {
                String::new()
            } else {
                format!("_{n}")
            };
            stem = format!("{clean_base}_{}{suffix}", &svg_hash[..8]);
            n += 1;
        }
        let png_name = format!("{stem}.png");
        let svg_name = format!("{stem}.svg");
        self.by_digest.insert(png_key, png_name.clone());
        self.by_digest.insert(svg_key, svg_name.clone());
        self.files.insert(format!("attachments/{png_name}"), png);
        self.files.insert(format!("originals/{svg_name}"), svg);
        png_name
    }

    pub fn render(&mut self, engine: &Engine, s: &str, name: Option<&str>) -> Resolved {
        let kind = engine.kind;
        if !engine.available {
            return Err(Issue::new(
                "RENDERER_UNAVAILABLE",
                format!(
                    "renderer '{kind}' is unavailable in this build (use a full build compiled with the `vega` feature; kept source)"
                ),
            ));
        }
        let s = if kind == "math" { s.trim() } else { s };
        let key = format!("render:{kind}:{}", digest(s.as_bytes()));
        if let Some(r) = self.resolved.get(&key) {
            return r.clone();
        }
        let rendered = match self.pre_rendered.remove(&key) {
            Some(pre) => pre,
            None => render::worker::run(kind, s, &self.theme, self.scale),
        };
        let result = rendered.map(|asset| {
            let base = name
                .map(|name| {
                    Path::new(name)
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                })
                .unwrap_or_else(|| {
                    let num = self.counter.entry(kind.into()).or_default();
                    *num += 1;
                    format!("{kind}_{num:03}")
                });
            let filename = self.add_rendered_pair(&base, asset.png, asset.svg);
            Resource {
                name: filename,
                size: Some(asset.size),
                remote: false,
            }
        });
        self.resolved.insert(key, result.clone());
        result
    }

    pub fn resolve(&mut self, src: &str, image: bool) -> Resolved {
        let key = format!("file:{image}:{src}");
        if let Some(r) = self.resolved.get(&key) {
            return r.clone();
        }
        let result = self.load(src, image);
        self.resolved.insert(key, result.clone());
        result
    }

    fn load(&mut self, src: &str, image: bool) -> Resolved {
        let invalid = |msg: &str| {
            Issue::new(
                if remote(src) {
                    "ASSET_DOWNLOAD_FAILED"
                } else {
                    "ASSET_NOT_FOUND"
                },
                format!("{src}: {msg}"),
            )
        };
        let (name, data) = if image
            && src
                .get(..11)
                .is_some_and(|s| s.eq_ignore_ascii_case("data:image/"))
        {
            let url =
                data_url::DataUrl::process(src).map_err(|_| invalid("invalid data:image URI"))?;
            let (data, _) = url
                .decode_to_vec()
                .map_err(|_| invalid("failed to decode data:image URI"))?;
            (format!("image_{}", &digest(&data)[..8]), data)
        } else if remote(src) {
            if !self.download {
                return Ok(Resource::url(src));
            }
            let url = Url::parse(src).expect("remote() already validated URL");
            let name = url
                .path_segments()
                .and_then(|mut p| p.next_back())
                .filter(|s| !s.is_empty())
                .unwrap_or("image");
            (
                percent_decode_str(name).decode_utf8_lossy().into_owned(),
                download(url, self.allow_private_net)?,
            )
        } else {
            let path = if is_windows_drive_path(src) {
                PathBuf::from(
                    percent_decode_str(src.split(['#', '?']).next().unwrap_or(""))
                        .decode_utf8_lossy()
                        .as_ref(),
                )
            } else {
                match Url::parse(src) {
                    Ok(url) => url
                        .to_file_path()
                        .map_err(|_| invalid("unsupported URI scheme or path"))?,
                    Err(_) => self.base.join(
                        percent_decode_str(src.split(['#', '?']).next().unwrap_or(""))
                            .decode_utf8_lossy()
                            .as_ref(),
                    ),
                }
            };
            let name = path
                .file_name()
                .ok_or_else(|| invalid("invalid file name"))?
                .to_string_lossy()
                .into_owned();
            if !path.is_file() {
                return Err(invalid("file not found"));
            }
            if !self.allow_outside_root {
                let canon = path.canonicalize().map_err(|e| invalid(&e.to_string()))?;
                if let Some(root) = &self.canonical_root
                    && !canon.starts_with(root)
                {
                    return Err(Issue::new(
                        "ASSET_OUTSIDE_ROOT",
                        format!(
                            "{src}: path resolves outside the input directory (pass --allow-outside-root to permit)"
                        ),
                    ));
                }
            }
            (name, fs::read(path).map_err(|e| invalid(&e.to_string()))?)
        };
        let (name, bytes) = if image {
            if let Ok(svg) = std::str::from_utf8(&data)
                && (name.to_ascii_lowercase().ends_with(".svg")
                    || svg
                        .trim_start_matches('\u{feff}')
                        .trim_start()
                        .starts_with('<'))
            {
                return self.render(
                    render::lookup("svg").expect("svg engine must exist"),
                    svg,
                    Some(&name),
                );
            }
            let fmt =
                image::guess_format(&data).map_err(|_| invalid("unrecognized image format"))?;
            let mut path = PathBuf::from(name);
            let bytes = if matches!(fmt, ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::Png) {
                // Validate headers and dimensions without decoding the full pixel buffer.
                ImageReader::with_format(Cursor::new(&data), fmt)
                    .into_dimensions()
                    .map_err(|e| invalid(&format!("invalid image header: {e}")))?;
                if !path.extension().is_some_and(|e| {
                    fmt.extensions_str()
                        .iter()
                        .any(|s| e.eq_ignore_ascii_case(s))
                }) {
                    path.set_extension(fmt.extensions_str()[0]);
                }
                data
            } else {
                let bitmap = image::load_from_memory_with_format(&data, fmt)
                    .map_err(|e| invalid(&format!("invalid image: {e}")))?;
                path.set_extension("png");
                let mut buf = Cursor::new(Vec::new());
                bitmap
                    .write_to(&mut buf, ImageFormat::Png)
                    .map_err(|e| invalid(&e.to_string()))?;
                buf.into_inner()
            };
            (path.to_string_lossy().into_owned(), bytes)
        } else {
            (name, data)
        };
        Ok(Resource {
            name: self.add("attachments", &name, bytes),
            size: None,
            remote: false,
        })
    }
}

fn is_windows_drive_path(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
}

fn is_disallowed_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        // Shared address space (RFC 6598: 100.64.0.0/10) and benchmarking (198.18.0.0/15).
        || (a == 100 && (64..=127).contains(&b))
        || (a == 198 && (18..=19).contains(&b))
}

fn is_disallowed_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_disallowed_ipv4(v4);
    }
    let seg0 = ip.segments()[0];
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        // Unique local (fc00::/7) and unicast link-local (fe80::/10).
        || (seg0 & 0xfe00) == 0xfc00
        || (seg0 & 0xffc0) == 0xfe80
}

fn is_disallowed_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_disallowed_ipv4(v4),
        IpAddr::V6(v6) => is_disallowed_ipv6(v6),
    }
}

fn check_remote_url(url: &Url, allow_private_net: bool) -> Result<(), String> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(format!("unsupported redirect scheme '{}'", url.scheme()));
    }
    if allow_private_net {
        return Ok(());
    }
    let host = url
        .host_str()
        .ok_or_else(|| "URL is missing a host".to_owned())?;
    let port = url.port_or_known_default().unwrap_or(80);
    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>() {
        if is_disallowed_ip(ip) {
            return Err(format!(
                "blocked private/non-public address {ip} (pass --allow-private-net to permit)"
            ));
        }
        return Ok(());
    }
    let addrs = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("DNS resolution failed for {host}: {e}"))?;
    let mut resolved_any = false;
    for addr in addrs {
        resolved_any = true;
        if is_disallowed_ip(addr.ip()) {
            return Err(format!(
                "host '{host}' resolved to private/non-public address {} (pass --allow-private-net to permit)",
                addr.ip()
            ));
        }
    }
    if !resolved_any {
        return Err(format!("host '{host}' resolved to no addresses"));
    }
    Ok(())
}

fn download(url: Url, allow_private_net: bool) -> Result<Vec<u8>, Issue> {
    const LIMIT: u64 = 25 * 1024 * 1024;
    if let Err(reason) = check_remote_url(&url, allow_private_net) {
        return Err(Issue::new(
            "EXTERNAL_RESOURCE_BLOCKED",
            format!("{url}: {reason}"),
        ));
    }
    let failure = |e: reqwest::Error| {
        Issue::new(
            "ASSET_DOWNLOAD_FAILED",
            format!("image download failed: {e}"),
        )
    };
    let too_large = || Issue::new("ASSET_TOO_LARGE", "remote image exceeds 25 MiB limit");
    let redirect = reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= 5 {
            attempt.error("too many redirects (limit: 5)")
        } else if let Err(reason) = check_remote_url(attempt.url(), allow_private_net) {
            attempt.error(format!("EXTERNAL_RESOURCE_BLOCKED: {reason}"))
        } else {
            attempt.follow()
        }
    });
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .redirect(redirect)
        .build()
        .map_err(failure)?;
    let response = client
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| {
            let msg = e.to_string();
            if msg.contains("EXTERNAL_RESOURCE_BLOCKED") {
                Issue::new("EXTERNAL_RESOURCE_BLOCKED", msg)
            } else {
                failure(e)
            }
        })?;
    if response.content_length().is_some_and(|n| n > LIMIT) {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    response
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| {
            Issue::new(
                "ASSET_DOWNLOAD_FAILED",
                format!("failed reading image: {e}"),
            )
        })?;
    if bytes.len() as u64 > LIMIT {
        return Err(too_large());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssrf_ip_classifier_blocks_private_and_metadata_ranges() {
        for blocked in [
            "127.0.0.1",
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fe80::1",
            "fc00::1",
            "::ffff:127.0.0.1",
            "::ffff:169.254.169.254",
        ] {
            let ip: IpAddr = blocked.parse().unwrap();
            assert!(is_disallowed_ip(ip), "{blocked} should be blocked");
        }
        for allowed in [
            "93.184.216.34",
            "1.1.1.1",
            "2606:2800:220:1:248:1893:25c8:1946",
        ] {
            let ip: IpAddr = allowed.parse().unwrap();
            assert!(!is_disallowed_ip(ip), "{allowed} should be allowed");
        }
    }

    #[test]
    fn colliding_svg_pairs_keep_aligned_attachment_and_original_names() {
        let mut assets = Assets::default();
        let first =
            assets.add_rendered_pair("diagram", b"png-1".to_vec(), b"<svg>1</svg>".to_vec());
        let second =
            assets.add_rendered_pair("diagram", b"png-2".to_vec(), b"<svg>2</svg>".to_vec());
        assert_eq!(first, "diagram.png");
        assert!(assets.files.contains_key("originals/diagram.svg"));
        let stem2 = Path::new(&second).file_stem().unwrap().to_string_lossy();
        assert!(
            assets
                .files
                .contains_key(&format!("attachments/{stem2}.png"))
        );
        assert!(assets.files.contains_key(&format!("originals/{stem2}.svg")));
    }

    #[test]
    fn sanitizes_windows_reserved_device_names_and_detects_drive_paths() {
        assert_eq!(Assets::sanitize_name("CON.png"), "_CON.png");
        assert_eq!(Assets::sanitize_name("aux.svg"), "_aux.svg");
        assert_eq!(Assets::sanitize_name("nul"), "_nul");
        assert_eq!(Assets::sanitize_name("LPT1.tar.gz"), "_LPT1.tar.gz");
        assert_eq!(Assets::sanitize_name("config.png"), "config.png");
        assert!(is_windows_drive_path(r"C:\docs\img.png"));
        assert!(is_windows_drive_path("D:/docs/img.png"));
        assert!(!is_windows_drive_path("https://example.com/a.png"));
        assert!(!is_windows_drive_path("file:///tmp/a.png"));
    }
}
