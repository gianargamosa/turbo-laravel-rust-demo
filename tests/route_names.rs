use app::routes::names::{self, Param};
use laravel::testing::prelude::*;
use serde_json::json;

fn url(name: &str, params: &[serde_json::Value]) -> String {
    let params = params.iter().cloned().map(Param).collect();
    names::url(name, params)
        .unwrap_or_else(|| panic!("there's no route named `{name}`"))
        .unwrap()
}

#[laravel::test]
async fn every_route_a_view_names_is_listed(_app: Application) {
    let mut unknown = Vec::new();
    for entry in walk("resources/views") {
        let source = std::fs::read_to_string(&entry).unwrap();
        for (at, _) in source.match_indices("route('") {
            let rest = &source[at + "route('".len()..];
            let name = &rest[..rest.find('\'').unwrap()];
            if names::url(name, Vec::new()).is_none() {
                unknown.push(format!("{}: {name}", entry.display()));
            }
        }
    }
    assert!(unknown.is_empty(), "views name routes that aren't listed: {unknown:#?}");
}

#[laravel::test]
async fn a_name_is_the_end_of_its_handlers_path(_app: Application) {
    assert_eq!(
        url("comments::store", &[json!(7)]),
        url("posts::comments::store", &[json!(7)])
    );
    assert_eq!(
        url("posts::show", &[json!({ "id": 3 })]),
        url("posts::show", &[json!(3)])
    );
    assert!(names::url("stats::show", Vec::new()).is_none());

    let error = names::url("store", Vec::new()).unwrap().unwrap_err();
    assert!(error.to_string().contains("is ambiguous"), "{error}");
}

fn walk(directory: &str) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(walk(path.to_str().unwrap()));
        } else if path.extension().is_some_and(|extension| extension == "html") {
            files.push(path);
        }
    }
    files
}
