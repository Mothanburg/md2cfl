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
const LEGACY_MANIFESTS: [&str; 2] = [".md2confluence.json", ".confluencer.json"];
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
        let p = root.join(file);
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
    let stage = if let Some(out) = destination {
        if out.file_name().is_none() || out.components().any(|c| matches!(c, Component::ParentDir))
        {
            return Err(conflict(out));
        }
        for p in out.ancestors().filter(|p| !p.as_os_str().is_empty()) {
            reject_symlink(p)?;
        }
        let parent = out
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        tempfile::tempdir_in(parent)?
    } else {
        tempfile::tempdir()?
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
        fs::write(new.join(name), data)?;
        manifest.files.insert(name.clone(), digest(data));
    }
    fs::write(
        new.join(MANIFEST),
        serde_json::to_vec_pretty(&manifest).map_err(failed)?,
    )?;
    if verify(&new, &source)? != manifest {
        return Err(invalid("staged file verification failed"));
    }
    let Some(out) = destination else {
        return Ok(());
    };
    // Serialize the sub-millisecond directory swap on the parent directory so
    // concurrent runs targeting sibling outputs wait briefly instead of failing.
    let parent = File::open(
        stage
            .path()
            .parent()
            .expect("staged tempdir must have a parent"),
    )?;
    parent.lock().map_err(failed)?;
    reject_symlink(out)?;
    if !out.try_exists()? {
        fs::rename(&new, out)?;
        return Ok(());
    }
    if !out.is_dir()
        || LEGACY_MANIFESTS
            .iter()
            .any(|legacy| out.join(legacy).symlink_metadata().is_ok())
    {
        return Err(conflict(out));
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
        let mut files = verify(out, &source)?.files;
        files.insert(MANIFEST.into(), digest(&fs::read(&old_path)?));
        files
    } else {
        BTreeMap::new()
    };
    for name in files.keys() {
        let p = out.join(name);
        reject_symlink(&p)?;
        if !old.contains_key(name) && p.try_exists()? {
            return Err(conflict(&p));
        }
    }
    let backup = stage.path().join("backup");
    prepare(&backup)?;
    let mut install: Vec<_> = manifest.files.into_keys().collect();
    install.push(MANIFEST.into());
    let result = replace(out, &new, &backup, &mut old, &install);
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
            let path = out.join(name);
            let saved = backup.join(name);
            fs::rename(&path, &saved)?;
            moved.push(name);
            if digest(&fs::read(saved)?) != *hash {
                return Err(conflict(&path));
            }
        }
        for name in install {
            fs::hard_link(new.join(name), out.join(name))?;
            installed.push(name);
        }
        Ok(())
    })();
    if let Err(issue) = result {
        let mut incomplete = false;
        for name in installed.iter().rev() {
            incomplete |= fs::remove_file(out.join(name)).is_err();
        }
        for name in moved.iter().rev() {
            incomplete |= fs::hard_link(backup.join(name), out.join(name)).is_err();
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
            fs::write(out.join(name), name).unwrap();
            old.insert(name.to_owned(), digest(name.as_bytes()));
        }
        fs::write(new.join(PAGE), "changed").unwrap();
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
            assert_eq!(fs::read_to_string(out.join(name)).unwrap(), *name);
        }
    }
}
