use std::fs;

use laravel::console::{Console, command};

/// Create a Stimulus controller in `resources/js/controllers`.
#[command("stimulus:make")]
async fn make_stimulus_controller(
    /// The controller's name, such as `clipboard`, `hello_world`, or `users/list`.
    name: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    let name = name.trim_end_matches("_controller").replace('-', "_");

    if !is_valid(&name) {
        console.error(format!(
            "`{name}` isn't a valid controller name. Use lowercase letters, digits, `_`, and `/` for folders."
        ));

        return Ok(1);
    }

    let file = format!("js/controllers/{name}_controller.js");
    let path = laravel::config().app.resource_path(&file);

    if path.exists() {
        console.error(format!("resources/{file} already exists."));

        return Ok(1);
    }

    let identifier = name.replace('/', "--").replace('_', "-");

    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory)?;
    }

    fs::write(&path, stub(&identifier))?;

    console.success(format!("Created resources/{file}."));
    console.line(format!(r#"Connect it with data-controller="{identifier}"."#));

    Ok(0)
}

fn is_valid(name: &str) -> bool {
    !name.is_empty()
        && name.split('/').all(|segment| {
            segment.starts_with(|first: char| first.is_ascii_lowercase())
                && segment
                    .chars()
                    .all(|char| char.is_ascii_lowercase() || char.is_ascii_digit() || char == '_')
        })
}

fn stub(identifier: &str) -> String {
    format!(
        "import {{ Controller }} from '@hotwired/stimulus';

// Connects to data-controller=\"{identifier}\"
export default class extends Controller {{
    connect() {{}}
}}
"
    )
}
