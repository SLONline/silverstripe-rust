//! `SilverStripe\RecipePlugin\RecipeInstaller` – the project and public files of recipes.
//!
//! silverstripe/recipe-plugin: RecipeInstaller::installProjectFiles() for every installed recipe
//! (`extra.project-files` into the project, `extra.public-files` into public/) and, after
//! create-project, the root composer.json's `project-files-installed` / `public-files-installed`.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::Package;

/// The files installed (relative paths): (project files, public files)
pub fn install_project_files(base: &Path, packages: &[Package], log: impl Fn(String)) -> Result<(Vec<String>, Vec<String>), String> {
    let mut project = vec![];
    let mut public = vec![];
    for p in packages.iter().filter(|p| p.kind() == "silverstripe-recipe") {
        let Some(extra) = p.extra() else { continue };
        let src_root = base.join(&p.install_path);
        for (key, source_dir, dest_dir, list) in [
            ("project-files", src_root.clone(), base.to_path_buf(), &mut project),
            ("public-files", src_root.join("public"), base.join("public"), &mut public),
        ] {
            let patterns: Vec<String> = extra.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
            if patterns.is_empty() {
                continue;
            }
            let label = if key == "project-files" { "project" } else { "public" };
            log(format!("Installing {label} files for recipe {}", p.name()));
            for rel in matching_files(&source_dir, &patterns) {
                let dest = dest_dir.join(&rel);
                if dest.exists() {
                    log(format!("  - Skipping {rel} (existing and modified in project)"));
                } else {
                    log(format!("  - Copying {rel}"));
                    if let Some(d) = dest.parent() {
                        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
                    }
                    std::fs::copy(source_dir.join(&rel), &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
                }
                list.push(rel);
            }
        }
    }
    project.sort();
    project.dedup();
    public.sort();
    public.dedup();
    Ok((project, public))
}

/// GlobPattern: the files under `root` that a pattern names, or that are in a folder it names
fn matching_files(root: &Path, patterns: &[String]) -> Vec<String> {
    let res: Vec<regex::Regex> = patterns.iter().filter_map(|p| glob_regex(p)).collect();
    let mut out = vec![];
    for file in all_files(root) {
        let rel = file.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
        // the file itself or one of its folders
        let mut prefixes = vec![rel.clone()];
        let mut cur = rel.as_str();
        while let Some((dir, _)) = cur.rsplit_once('/') {
            prefixes.push(dir.to_string());
            cur = dir;
        }
        if prefixes.iter().any(|x| res.iter().any(|re| re.is_match(x))) {
            out.push(rel);
        }
    }
    out.sort();
    out
}

fn glob_regex(pattern: &str) -> Option<regex::Regex> {
    let mut re = String::from("^");
    let mut chars = pattern.trim_start_matches("./").chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' if chars.peek() == Some(&'*') => {
                chars.next();
                re += ".*";
            }
            '*' => re += "[^/]*",
            '?' => re += "[^/]",
            c => re += &regex::escape(&c.to_string()),
        }
    }
    re += "$";
    regex::Regex::new(&re).ok()
}

fn all_files(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(p);
            }
        }
    }
    out
}

/// RecipePlugin::onPostCreateProject(): the root's project-files / public-files become the lists
/// of what the recipes installed
pub fn update_root_composer_json(base: &Path, installed: &(Vec<String>, Vec<String>)) -> Result<(), String> {
    let path = base.join("composer.json");
    let src = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let Value::Object(root) = serde_json::from_str::<Value>(&src).map_err(|e| format!("composer.json: {e}"))? else {
        return Err("composer.json is not an object".into());
    };
    let strs = |v: &[String]| Value::Array(v.iter().map(|s| Value::String(s.clone())).collect());
    let mut out = Map::new();
    let mut extra_done = false;
    let make_extra = |old: Option<&Map<String, Value>>| {
        let mut e = Map::new();
        for (k, v) in old.into_iter().flatten() {
            if k != "project-files" && k != "public-files" && k != "project-files-installed" && k != "public-files-installed" {
                e.insert(k.clone(), v.clone());
            }
        }
        e.insert("project-files-installed".into(), strs(&installed.0));
        e.insert("public-files-installed".into(), strs(&installed.1));
        Value::Object(e)
    };
    for (k, v) in &root {
        if k == "extra" {
            out.insert(k.clone(), make_extra(v.as_object()));
            extra_done = true;
        } else {
            if k == "config" && !extra_done {
                out.insert("extra".into(), make_extra(None));
                extra_done = true;
            }
            out.insert(k.clone(), v.clone());
        }
    }
    if !extra_done {
        out.insert("extra".into(), make_extra(None));
    }
    std::fs::write(&path, crate::composer_json(&Value::Object(out))).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn globs() {
        let re = super::glob_regex("app/*").unwrap();
        assert!(re.is_match("app/_config"));
        assert!(!re.is_match("app/_config/mysite.yml"));
        assert!(super::glob_regex(".htaccess").unwrap().is_match(".htaccess"));
    }
}
