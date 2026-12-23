//! Transactional publication with SHA-256 manifest verification, symlink
//! protection, serialized parent locking, and automatic rollback on failure.

use crate::{assets::digest, diagnostics::Issue};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io,
    path::{Component, Path, PathBuf},
};

const MANIFEST: &str = ".md2cfl.json";
pub const PAGE: &str = "page.storage.xhtml";
const FOLDERS: [&str; 2] = ["attachments", "originals"];

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Manifest {
    schema_version: u32,
    generator: String,
    generator_version: String,
    source: PathBuf,
    files: BTreeMap<String, String>,
}

fn invalid(e: impl ToString) -> Issue {
    Issue::new(
        "MANIFEST_INVALID",
        format!("invalid manifest: {}", e.to_string()),
    )
}

fn conflict(p: &Path) -> Issue {
    Issue::new(
        "OUTPUT_CONFLICT",
        format!("output conflict, refusing to modify {}", p.display()),
    )
}

fn failed(e: impl ToString) -> Issue {
    Issue::new(
        "PUBLISH_FAILED",
        format!("publish failed: {}", e.to_string()),
    )
}

impl From<io::Error> for Issue {
    fn from(e: io::Error) -> Self {
        failed(e)
    }
}

fn safe_path(name: &str) -> bool {
    if name == PAGE {
        return true;
    }
    name.split_once('/').is_some_and(|(dir, file)| {
        FOLDERS.contains(&dir)
            && !file.is_empty()
            && !matches!(file, "." | "..")
            && !file.contains(['\\', '/', '\0'])
            && !file.chars().any(char::is_control)
    })
}

fn join_rel(root: &Path, rel: &str) -> PathBuf {
    rel.split('/')
        .fold(root.to_path_buf(), |p, seg| p.join(seg))
}

#[cfg(unix)]
fn lock_parent(dir: &Path) -> Result<File, Issue> {
    let parent = File::open(dir)?;
    parent.lock().map_err(failed)?;
    Ok(parent)
}

#[cfg(not(unix))]
fn lock_parent(dir: &Path) -> Result<File, Issue> {
    let key = dir.canonicalize()?.to_string_lossy().to_lowercase();
    let lock_path = std::env::temp_dir().join(format!(
        "md2cfl-lock-{}.lock",
        &digest(key.as_bytes())[..16]
    ));
    let file = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(lock_path)?;
    file.lock().map_err(failed)?;
    Ok(file)
}

fn reject_symlink(p: &Path) -> Result<(), Issue> {
    match p.symlink_metadata() {
        Ok(m) if m.is_symlink() => Err(conflict(p)),
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

fn verify(root: &Path, source: &Path) -> Result<Manifest, Issue> {
    let path = root.join(MANIFEST);
    reject_symlink(&path)?;
    if !path.is_file() {
        return Err(invalid(path.display()));
    }
    let m: Manifest = serde_json::from_slice(&fs::read(&path)?).map_err(invalid)?;
    if m.schema_version != 1 || m.generator != "md2cfl" || !m.files.contains_key(PAGE) {
        return Err(invalid("schema version or generator mismatch"));
    }
    if m.source != source {
        return Err(conflict(&path));
    }
    for (file, hash) in &m.files {
        if !safe_path(file) || hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(invalid(file));
        }
        let p = join_rel(root, file);
        reject_symlink(&p)?;
        if !p.is_file() || digest(&fs::read(&p)?) != *hash {
            return Err(conflict(&p));
        }
    }
    Ok(m)
}

fn validate_refs(files: &BTreeMap<String, Vec<u8>>) -> Result<(), Issue> {
    let page = std::str::from_utf8(&files[PAGE]).map_err(failed)?;
    let wrapped = format!(r#"<root xmlns:ac="urn:ac" xmlns:ri="urn:ri">{page}</root>"#);
    let xml = roxmltree::Document::parse(&wrapped).map_err(failed)?;
    let refs = xml
        .descendants()
        .filter(|n| n.has_tag_name(("urn:ri", "attachment")))
        .map(|n| {
            format!(
                "attachments/{}",
                n.attribute(("urn:ri", "filename")).unwrap_or_default()
            )
        })
        .collect::<BTreeSet<_>>();
    let attachments = files
        .keys()
        .filter(|s| s.starts_with("attachments/"))
        .cloned()
        .collect();
    if refs != attachments {
        return Err(failed("attachment references do not match staged files"));
    }
    Ok(())
}

fn prepare(root: &Path) -> io::Result<()> {
    fs::create_dir(root)?;
    for dir in FOLDERS {
        fs::create_dir(root.join(dir))?;
    }
    Ok(())
}

/// Stage, verify, and optionally publish generated package files to `destination`.
pub fn publish(
    input: &Path,
    destination: Option<&Path>,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<(), Issue> {
    validate_refs(files)?;
    let source = if input == Path::new("-") {
        PathBuf::from("<stdin>")
    } else {
        input.canonicalize()?
    };
    let (stage, resolved_out) = if let Some(out) = destination {
        let Some(file_name) = out.file_name() else {
            return Err(conflict(out));
        };
        if out.components().any(|c| matches!(c, Component::ParentDir)) {
            return Err(conflict(out));
        }
        reject_symlink(out)?;
        let parent = out
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let parent = parent.canonicalize()?;
        let out = parent.join(file_name);
        reject_symlink(&out)?;
        (tempfile::tempdir_in(&parent)?, Some((parent, out)))
    } else {
        (tempfile::tempdir()?, None)
    };
    let new = stage.path().join("new");
    prepare(&new)?;
    let mut manifest = Manifest {
        schema_version: 1,
        generator: "md2cfl".into(),
        generator_version: env!("CARGO_PKG_VERSION").into(),
        source: source.clone(),
        files: BTreeMap::new(),
    };
    for (name, data) in files {
        if !safe_path(name) {
            return Err(invalid(name));
        }
        fs::write(join_rel(&new, name), data)?;
        manifest.files.insert(name.clone(), digest(data));
    }
    fs::write(
        new.join(MANIFEST),
        serde_json::to_vec_pretty(&manifest).map_err(failed)?,
    )?;
    if verify(&new, &source)? != manifest {
        return Err(invalid("staged file verification failed"));
    }
    let Some((parent, out)) = resolved_out else {
        return Ok(());
    };
    // Serialize the sub-millisecond directory swap on the parent directory so
    // concurrent runs targeting sibling outputs wait briefly instead of failing.
    let _lock = lock_parent(&parent)?;
    reject_symlink(&out)?;
    if !out.try_exists()? {
        fs::rename(&new, &out)?;
        return Ok(());
    }
    if !out.is_dir() {
        return Err(conflict(&out));
    }
    for dir in FOLDERS {
        let p = out.join(dir);
        reject_symlink(&p)?;
        if p.try_exists()? && !p.is_dir() {
            return Err(conflict(&p));
        }
    }
    let old_path = out.join(MANIFEST);
    reject_symlink(&old_path)?;
    let mut old = if old_path.try_exists()? {
        let mut files = verify(&out, &source)?.files;
        files.insert(MANIFEST.into(), digest(&fs::read(&old_path)?));
        files
    } else {
        BTreeMap::new()
    };
    for name in files.keys() {
        let p = join_rel(&out, name);
        reject_symlink(&p)?;
        if !old.contains_key(name) && p.try_exists()? {
            return Err(conflict(&p));
        }
    }
    let backup = stage.path().join("backup");
    prepare(&backup)?;
    let mut install: Vec<_> = manifest.files.into_keys().collect();
    install.push(MANIFEST.into());
    let result = replace(&out, &new, &backup, &mut old, &install);
    if let Err((issue, true)) = result {
        let path = stage.keep();
        return Err(failed(format!(
            "{}; rollback incomplete, backup preserved at {}",
            issue.message,
            path.display()
        )));
    }
    result.map_err(|(e, _)| e)
}

// Keep backups until the manifest is installed. Hard links fail on a newly
// appeared destination, unlike rename, which would silently overwrite it.
fn replace(
    out: &Path,
    new: &Path,
    backup: &Path,
    old: &mut BTreeMap<String, String>,
    install: &[String],
) -> Result<(), (Issue, bool)> {
    let mut moved = Vec::new();
    let mut installed = Vec::new();
    let mut created = Vec::new();
    let result = (|| -> Result<(), Issue> {
        for folder in FOLDERS {
            let dir = out.join(folder);
            if !dir.try_exists()? {
                fs::create_dir(&dir)?;
                created.push(dir);
            }
        }
        for (name, hash) in old.iter() {
            let path = join_rel(out, name);
            let saved = join_rel(backup, name);
            fs::rename(&path, &saved)?;
            moved.push(name);
            if digest(&fs::read(saved)?) != *hash {
                return Err(conflict(&path));
            }
        }
        for name in install {
            fs::hard_link(join_rel(new, name), join_rel(out, name))?;
            installed.push(name);
        }
        Ok(())
    })();
    if let Err(issue) = result {
        let mut incomplete = false;
        for name in installed.iter().rev() {
            incomplete |= fs::remove_file(join_rel(out, name)).is_err();
        }
        for name in moved.iter().rev() {
            incomplete |= fs::hard_link(join_rel(backup, name), join_rel(out, name)).is_err();
        }
        for dir in created {
            incomplete |= fs::remove_dir(dir).is_err();
        }
        return Err((issue, incomplete));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rollback_when_manifest_install_fails() {
        let root = tempfile::tempdir().unwrap();
        let [out, new, backup] = ["out", "new", "backup"].map(|s| root.path().join(s));
        for d in [&out, &new, &backup] {
            prepare(d).unwrap();
        }
        let mut old = BTreeMap::new();
        for name in [PAGE, MANIFEST, "originals/old.svg", "attachments/old.png"] {
            fs::write(join_rel(&out, name), name).unwrap();
            old.insert(name.to_owned(), digest(name.as_bytes()));
        }
        fs::write(join_rel(&new, PAGE), "changed").unwrap();
        let (_, incomplete) = replace(
            &out,
            &new,
            &backup,
            &mut old,
            &[PAGE.into(), MANIFEST.into()],
        )
        .unwrap_err();
        assert!(!incomplete);
        for name in old.keys() {
            assert_eq!(fs::read_to_string(join_rel(&out, name)).unwrap(), *name);
        }
    }

    #[cfg(unix)]
    #[test]
    fn allows_symlinked_parent_dir_while_rejecting_symlinked_output() {
        let root = tempfile::tempdir().unwrap();
        let real_parent = root.path().join("real");
        fs::create_dir(&real_parent).unwrap();
        let parent_link = root.path().join("var_like");
        std::os::unix::fs::symlink(&real_parent, &parent_link).unwrap();

        let input = root.path().join("doc.md");
        fs::write(&input, "# hi").unwrap();
        let mut files = BTreeMap::new();
        files.insert(PAGE.into(), b"<p>hi</p>".to_vec());

        // Publishing through a symlinked parent (such as /var or /tmp on macOS) succeeds.
        let out_under_link = parent_link.join("doc.confluence");
        publish(&input, Some(&out_under_link), &files).unwrap();
        assert!(real_parent.join("doc.confluence").join(PAGE).is_file());

        // Publishing directly to a symlink target is still rejected.
        let direct_link = root.path().join("direct_link");
        std::os::unix::fs::symlink(real_parent.join("doc.confluence"), &direct_link).unwrap();
        let err = publish(&input, Some(&direct_link), &files).unwrap_err();
        assert_eq!(err.code, "OUTPUT_CONFLICT");
    }
}
