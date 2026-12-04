use ai::{ToolCall, ToolResult};
use app::agents::summary;
use serde_json::json;

fn call(name: &str) -> ToolCall {
    ToolCall {
        id: "call_1".into(),
        name: name.into(),
        input: json!({}),
    }
}

fn result(output: &str, is_error: bool) -> ToolResult {
    ToolResult {
        id: "call_1".into(),
        name: String::new(),
        output: output.into(),
        is_error,
    }
}

#[test]
fn listing_posts_is_summarized_by_how_many_were_found() {
    let listing = result("#2: Second\n#1: First", false);

    assert_eq!(summary(&call("list_posts"), &listing).as_deref(), Some("2 posts"));
    assert_eq!(
        summary(&call("list_posts"), &result("#1: First", false)).as_deref(),
        Some("1 post")
    );
    assert_eq!(
        summary(&call("list_posts"), &result("There are no posts yet.", false)).as_deref(),
        Some("0 posts")
    );
}

#[test]
fn reading_a_post_is_summarized_by_its_title() {
    let post = result("Hello Turbo\n\nStreams are neat.", false);

    assert_eq!(summary(&call("read_post"), &post).as_deref(), Some("Hello Turbo"));
    assert_eq!(
        summary(&call("read_post"), &result("There's no post #7.", false)).as_deref(),
        Some("Not found")
    );
}

#[test]
fn failed_and_unknown_calls_have_no_summary() {
    assert_eq!(summary(&call("read_post"), &result("Bad input", true)), None);
    assert_eq!(summary(&call("mystery"), &result("Done", false)), None);
}

#[test]
fn searching_knowledge_is_summarized_by_its_sources() {
    let found = result(
        "[1] Refund policy\nRefunds take five days.\n\n---\n\n[2] Shipping <https://acme.test/shipping>\nWe ship.\n\n---\n\n[3] Refund policy\nTo the original card.",
        false,
    );

    assert_eq!(
        summary(&call("search_knowledge"), &found).as_deref(),
        Some("Refund policy, Shipping")
    );
    assert_eq!(
        summary(
            &call("search_knowledge"),
            &result("The knowledge base has nothing on this.", false)
        )
        .as_deref(),
        Some("Nothing found")
    );
}
