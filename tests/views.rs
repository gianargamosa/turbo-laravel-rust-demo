use std::path::{Path, PathBuf};

use app::views::Stencil;
use laravel::testing::prelude::*;

#[laravel::test]
async fn every_view_parses(_app: Application) {
    let stencil = Stencil::new();
    let failures: Vec<String> = walk(Path::new("resources/views"))
        .into_iter()
        .filter_map(|path| {
            let source = std::fs::read_to_string(&path).unwrap();
            let error = stencil.check(&path.display().to_string(), &source).err()?;
            Some(error.to_string())
        })
        .collect();
    assert!(failures.is_empty(), "views that don't parse: {failures:#?}");
}

#[laravel::test]
async fn every_component_a_view_uses_exists(_app: Application) {
    let mut missing = Vec::new();
    for path in walk(Path::new("resources/views")) {
        let source = std::fs::read_to_string(&path).unwrap();
        for (at, _) in source.match_indices("<x-") {
            let name: String = source[at + 3..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
                .collect();
            if name.is_empty() || name == "slot" || name.starts_with("slot:") {
                continue;
            }
            let file = Path::new("resources/views/components").join(format!("{}.html", name.replace('.', "/")));
            if !file.exists() {
                missing.push(format!("{}: <x-{name}>", path.display()));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "views use components that don't exist: {missing:#?}"
    );
}

/// A package's views are Jinja, which stencil can't render, so each one the app names needs a
/// stencil override. The framework's auth emails are covered by the tests that send them.
#[laravel::test]
async fn every_package_view_the_app_renders_is_overridden(_app: Application) {
    let mut missing = Vec::new();
    for path in walk_with(Path::new("src"), "rs") {
        let source = std::fs::read_to_string(&path).unwrap();
        for (at, _) in source.match_indices("view(\"") {
            let rest = &source[at + "view(\"".len()..];
            let name = &rest[..rest.find('"').unwrap()];
            let Some((package, view)) = name.split_once("::") else {
                continue;
            };
            let file = Path::new("resources/views/vendor")
                .join(package)
                .join(format!("{}.html", view.replace('.', "/")));
            if !file.exists() {
                missing.push(format!("{}: {name} needs {}", path.display(), file.display()));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "package views without a stencil override: {missing:#?}"
    );
}

fn walk(directory: &Path) -> Vec<PathBuf> {
    walk_with(directory, "html")
}

fn walk_with(directory: &Path, extension: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(walk_with(&path, extension));
        } else if path.extension().is_some_and(|found| found == extension) {
            files.push(path);
        }
    }
    files
}
