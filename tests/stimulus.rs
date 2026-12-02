use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use laravel::testing::prelude::*;

/// An application whose `resources` folder is a fresh temporary directory, because
/// `stimulus:make` writes real files.
fn create() -> Application {
    static NEXT: AtomicU32 = AtomicU32::new(0);

    let base = std::env::temp_dir().join(format!(
        "stimulus-make-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&base).unwrap();

    for env in [".env", ".env.testing"] {
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(env);

        if source.exists() {
            fs::copy(source, base.join(env)).unwrap();
        }
    }

    app::testing::configure().for_testing(base).create()
}

fn controller(name: &str) -> PathBuf {
    laravel::config()
        .app
        .resource_path(format!("js/controllers/{name}_controller.js"))
}

#[laravel::test(app = create)]
async fn it_creates_a_controller(app: Application) {
    app.command("stimulus:make hello_world")
        .await
        .assert_successful()
        .assert_error_output_contains("Created resources/js/controllers/hello_world_controller.js.")
        .assert_output_contains(r#"data-controller="hello-world""#);

    let source = fs::read_to_string(controller("hello_world")).unwrap();

    assert!(source.contains("import { Controller } from '@hotwired/stimulus';"));
    assert!(source.contains("export default class extends Controller"));
}

#[laravel::test(app = create)]
async fn it_accepts_dashes_folders_and_a_controller_suffix(app: Application) {
    app.command("stimulus:make users/list-item_controller")
        .await
        .assert_successful()
        .assert_output_contains(r#"data-controller="users--list-item""#);

    assert!(controller("users/list_item").exists());
}

#[laravel::test(app = create)]
async fn it_never_overwrites_a_controller(app: Application) {
    app.command("stimulus:make clipboard").await.assert_successful();
    fs::write(controller("clipboard"), "// mine").unwrap();

    app.command("stimulus:make clipboard")
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("already exists");

    assert_eq!(fs::read_to_string(controller("clipboard")).unwrap(), "// mine");
}

#[laravel::test(app = create)]
async fn it_rejects_invalid_names(app: Application) {
    for name in ["Clipboard", "../escape", "users//list", "9lives", "two words"] {
        app.command_args(["stimulus:make", name])
            .await
            .assert_exit_code(1)
            .assert_error_output_contains("isn't a valid controller name");
    }

    assert!(!laravel::config().app.resource_path("js").exists());
}
