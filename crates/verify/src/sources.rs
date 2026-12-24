//! Syntactic Rust dependencies, not compiler name resolution. Analyze both
//! sides of cfg switches. Unresolved paths are retained rather than guessed.
use crate::Result;
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use syn::{
    Expr, ItemMod, Lit, Meta, UseTree,
    visit::{self, Visit},
};

type Set = BTreeSet<String>;

#[derive(Default, Serialize)]
struct Analysis {
    // Edges point from consumer to provider; labels describe the evidence.
    dependencies: BTreeMap<String, BTreeMap<String, Set>>,
    unresolved: BTreeMap<String, Set>,
    affected: Set,
    unindexed: Set,
}

impl Analysis {
    fn edge(&mut self, consumer: &str, provider: &str, kind: &str) {
        if consumer != provider {
            self.dependencies
                .entry(consumer.into())
                .or_default()
                .entry(provider.into())
                .or_default()
                .insert(kind.into());
        }
    }

    fn impact(&mut self, changes: &[String]) {
        let mut reverse: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (consumer, providers) in &self.dependencies {
            for provider in providers.keys() {
                reverse.entry(provider).or_default().push(consumer);
            }
        }
        let mut pending = Vec::new();
        for path in changes {
            let path = path.replace('\\', "/");
            let path = path.trim_start_matches("./");
            if !self.dependencies.contains_key(path) && !reverse.contains_key(path) {
                self.unindexed.insert(path.to_owned());
            }
            pending.push(path.to_owned());
        }
        while let Some(next) = pending.pop() {
            if self.affected.insert(next.clone()) {
                pending.extend(
                    reverse
                        .get(next.as_str())
                        .into_iter()
                        .flatten()
                        .map(|s| s.to_string()),
                );
            }
        }
    }
}

#[derive(Default)]
struct References {
    imports: Set,
    assets: Set,
}

impl References {
    fn uses(&mut self, prefix: &str, tree: &UseTree) {
        match tree {
            UseTree::Path(p) => self.uses(&format!("{prefix}{}::", p.ident), &p.tree),
            UseTree::Group(g) => {
                for item in &g.items {
                    self.uses(prefix, item);
                }
            }
            UseTree::Name(n) => {
                self.imports.insert(format!("{prefix}{}", n.ident));
            }
            UseTree::Rename(r) => {
                self.imports.insert(format!("{prefix}{}", r.ident));
            }
            UseTree::Glob(_) => {
                self.imports.insert(format!("{prefix}*"));
            }
        }
    }
}

impl<'ast> Visit<'ast> for References {
    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        self.uses("", &item.tree);
    }
    fn visit_path(&mut self, path: &'ast syn::Path) {
        if path.segments.len() > 1 {
            self.imports.insert(
                path.segments
                    .iter()
                    .map(|s| s.ident.to_string())
                    .collect::<Vec<_>>()
                    .join("::"),
            );
        }
        visit::visit_path(self, path);
    }
    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        if ["include_bytes", "include_str", "include"]
            .iter()
            .any(|name| mac.path.is_ident(name))
        {
            if let Ok(name) = mac.parse_body::<syn::LitStr>() {
                self.assets.insert(name.value());
            } else {
                self.imports
                    .insert(format!("{}!(computed)", mac.path.segments[0].ident));
            }
        }
    }
    // An inline module has a different `super`; process it in its own scope.
    fn visit_item_mod(&mut self, _: &'ast ItemMod) {}
}

fn relative(root: &Path, path: &Path) -> Result<String> {
    Ok(path
        .canonicalize()?
        .strip_prefix(root)?
        .to_string_lossy()
        .replace('\\', "/"))
}

struct Index<'a> {
    root: &'a Path,
    visiting: Set,
    modules: BTreeMap<String, String>,
    refs: Vec<(String, String, References)>,
    graph: &'a mut Analysis,
}

impl Index<'_> {
    fn file(&mut self, scope: &str, path: &Path, directory: &Path) -> Result<()> {
        let file = relative(self.root, path)?;
        if !self.visiting.insert(file.clone()) {
            return Err(format!("Recursive #[path] in {file}").into());
        }
        let syntax =
            syn::parse_file(&fs::read_to_string(path)?).map_err(|e| format!("{file}: {e}"))?;
        self.graph.dependencies.entry(file.clone()).or_default();
        self.items(scope, &file, directory, &syntax.items)?;
        self.visiting.remove(&file);
        Ok(())
    }

    fn items(
        &mut self,
        scope: &str,
        file: &str,
        directory: &Path,
        items: &[syn::Item],
    ) -> Result<()> {
        self.modules.insert(scope.into(), file.into());
        let mut refs = References::default();
        for item in items {
            refs.visit_item(item);
            let syn::Item::Mod(m) = item else { continue };
            let child = format!("{scope}::{}", m.ident);
            let nested = directory.join(m.ident.to_string());
            if let Some((_, body)) = &m.content {
                self.items(&child, file, &nested, body)?;
                continue;
            }
            let explicit = m.attrs.iter().find_map(|attr| {
                if !attr.path().is_ident("path") {
                    return None;
                }
                if let Meta::NameValue(v) = &attr.meta
                    && let Expr::Lit(expr) = &v.value
                    && let Lit::Str(path) = &expr.lit
                {
                    Some(path.value())
                } else {
                    None
                }
            });
            let (path, next) = if let Some(name) = explicit {
                let path = self.root.join(file).parent().unwrap().join(name);
                let next = path.parent().unwrap().to_owned();
                (path, next)
            } else if nested.with_extension("rs").is_file() {
                (nested.with_extension("rs"), nested)
            } else {
                (nested.join("mod.rs"), nested)
            };
            if !path.is_file() {
                self.graph
                    .unresolved
                    .entry(file.into())
                    .or_default()
                    .insert(format!("mod {child}"));
                continue;
            }
            let provider = relative(self.root, &path)?;
            self.graph.edge(file, &provider, "mod");
            self.file(&child, &path, &next)?;
        }
        self.refs.push((scope.into(), file.into(), refs));
        Ok(())
    }

    fn resolve(self, crates: &BTreeMap<String, String>) -> Result<()> {
        for (scope, file, refs) in self.refs {
            for asset in refs.assets {
                let path = self.root.join(&file).parent().unwrap().join(&asset);
                if path.is_file() {
                    self.graph
                        .edge(&file, &relative(self.root, &path)?, "include");
                } else {
                    self.graph
                        .unresolved
                        .entry(file.clone())
                        .or_default()
                        .insert(asset);
                }
            }
            for name in refs.imports {
                let mut parts = name.split("::").peekable();
                let first = *parts.peek().unwrap();
                if let Some(root) = crates.get(first) {
                    self.graph.edge(&file, root, "workspace import");
                    continue;
                }
                if matches!(first, "std" | "core" | "alloc" | "Self") {
                    continue;
                }
                let mut base = scope.to_string();
                if first == "crate" {
                    base = "crate".into();
                    parts.next();
                }
                if first == "self" {
                    parts.next();
                }
                while parts.peek() == Some(&"super") {
                    if let Some((parent, _)) = base.rsplit_once("::") {
                        base = parent.into();
                    }
                    parts.next();
                }
                let mut provider = if matches!(first, "super" | "self" | "crate") {
                    self.modules.get(&base)
                } else {
                    None
                };
                for segment in parts {
                    base.push_str("::");
                    base.push_str(segment);
                    let Some(found) = self.modules.get(&base) else {
                        break;
                    };
                    provider = Some(found);
                }
                if let Some(provider) = provider {
                    self.graph.edge(&file, provider, "module path");
                } else if first.chars().next().is_some_and(char::is_lowercase) {
                    self.graph
                        .unresolved
                        .entry(file.clone())
                        .or_default()
                        .insert(name);
                }
            }
        }
        Ok(())
    }
}

pub fn analyze(changes: &[String]) -> Result<()> {
    let output = Command::new("cargo")
        .args([
            "metadata",
            "--locked",
            "--offline",
            "--format-version",
            "1",
            "--no-deps",
        ])
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    let root = PathBuf::from(metadata["workspace_root"].as_str().unwrap()).canonicalize()?;
    let mut graph = Analysis::default();
    let mut targets = Vec::new();
    let mut crates = BTreeMap::new();
    let mut manifests = BTreeMap::new();
    for package in metadata["packages"].as_array().unwrap() {
        let manifest = relative(&root, Path::new(package["manifest_path"].as_str().unwrap()))?;
        manifests.insert(package["name"].as_str().unwrap(), manifest.clone());
        for target in package["targets"].as_array().unwrap() {
            let path = PathBuf::from(target["src_path"].as_str().unwrap());
            let file = relative(&root, &path)?;
            if target["kind"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "lib" || v == "cdylib")
            {
                crates.insert(
                    target["name"].as_str().unwrap().replace('-', "_"),
                    file.clone(),
                );
            }
            graph.edge(&file, &manifest, "manifest");
            graph.edge(&manifest, "Cargo.toml", "workspace");
            graph.edge(&manifest, "Cargo.lock", "lockfile");
            targets.push(path);
        }
    }
    for package in metadata["packages"].as_array().unwrap() {
        let consumer = &manifests[package["name"].as_str().unwrap()];
        for dep in package["dependencies"].as_array().unwrap() {
            if dep.get("path").is_some()
                && let Some(provider) = manifests.get(dep["name"].as_str().unwrap())
            {
                graph.edge(consumer, provider, "workspace dependency");
            }
        }
    }
    for path in targets {
        let mut index = Index {
            root: &root,
            visiting: Set::new(),
            modules: BTreeMap::new(),
            refs: Vec::new(),
            graph: &mut graph,
        };
        index.file("crate", &path, path.parent().unwrap())?;
        index.resolve(&crates)?;
    }
    graph.impact(changes);
    println!("{}", serde_json::to_string_pretty(&graph)?);
    if !graph.unindexed.is_empty() {
        return Err("Unindexed change: full review required".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workspace_paths_include_nested_modules_and_macro_arguments_are_not_code() {
        let syntax = syn::parse_file(
            r#"
            use crate::lab::{self, verification::Frame};
            fn f() { let _ = "use crate::bogus::Thing;"; super::kit::draw(); }
            const ART: &str = include_str!("asset.txt");
        "#,
        )
        .unwrap();
        let mut refs = References::default();
        refs.visit_file(&syntax);
        assert!(refs.imports.contains("crate::lab::verification::Frame"));
        assert!(refs.imports.contains("super::kit::draw"));
        assert!(!refs.imports.iter().any(|name| name.contains("bogus")));
        assert!(refs.assets.contains("asset.txt"));
    }
    #[test]
    fn reverse_impact_terminates_on_cycles_and_reports_unknown_paths() {
        let mut graph = Analysis::default();
        graph.edge("a", "b", "mod");
        graph.edge("b", "a", "module path");
        graph.edge("b", "icons/logo", "include");
        graph.impact(&["icons\\logo".into(), "missing".into()]);
        assert!(graph.affected.contains("a"));
        assert_eq!(graph.unindexed, ["missing".to_owned()].into());
    }
}
