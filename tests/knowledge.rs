use ai::{Ai, Tool};
use app::agents::{KnowledgeQuery, SearchKnowledge};
use app::knowledge::{self, IndexKnowledgeSource};
use app::models::{KnowledgeChunk, KnowledgeSource, SourceKind, SourceStatus, User};
use laravel::broadcast;
use laravel::http::client::{self, Attachment as Upload};
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;

/// A page on a public address, so the fetch needs no DNS lookup.
const PAGE: &str = "http://93.184.215.14/help/shipping";

/// Embeddings that put texts about refunds and money back in one direction and everything else
/// in another, so searches by meaning are predictable.
fn embed_by_topic(text: &str) -> Vec<f32> {
    let text = text.to_lowercase();
    let about_refunds = ["refund", "money back"].iter().any(|word| text.contains(word));
    let mut vector = vec![0.0; knowledge::DIMENSIONS as usize];
    vector[usize::from(!about_refunds)] = 1.0;
    vector
}

async fn article(title: &str, body: &str) -> laravel::Result<KnowledgeSource> {
    let source = create!(KnowledgeSource {
        title,
        kind: SourceKind::Text,
        body: Some(body),
        status: SourceStatus::Pending,
        chunks_count: 0,
    })
    .await?;

    IndexKnowledgeSource { source: source.clone() }.dispatch().await?;

    Ok(KnowledgeSource::find(source.id).await?.expect("the source"))
}

async fn sources() -> laravel::Result<Vec<KnowledgeSource>> {
    KnowledgeSource::query().order_by(KnowledgeSource::id.asc()).get().await
}

#[laravel::test]
async fn an_article_is_split_into_passages_and_embedded(app: Application) -> laravel::Result<()> {
    let ai = app.swap(Ai::fake());
    let broadcasts = broadcast::fake();
    let user = User::factory().create().await?;

    app.post("/knowledge")
        .acting_as(&user)
        .form([
            ("kind", "text"),
            ("title", "Refund policy"),
            (
                "body",
                "Refunds take five business days.\n\nWe refund to the original card.",
            ),
        ])
        .await
        .assert_redirect_contains("/knowledge/")
        .assert_session_has("notice", "Source added. It's being indexed.");

    let [source] = sources().await?.try_into().expect("one source");
    let chunks = source.chunks().get().await?;

    assert_eq!(
        (source.status, source.chunks_count, source.user_id),
        (SourceStatus::Ready, 1, Some(user.id))
    );
    assert!(source.indexed_at.is_some());
    assert_eq!(
        chunks[0].content,
        "Refunds take five business days.\n\nWe refund to the original card."
    );
    ai.assert_embedded(|embedded| {
        embedded.inputs == ["Refund policy\n\nRefunds take five business days.\n\nWe refund to the original card."]
            && embedded.dimensions == Some(knowledge::DIMENSIONS)
    });
    // Open pages refresh as it's queued, then when it's done.
    let refreshes = broadcasts.broadcast_named(turbo::BROADCAST_EVENT);
    assert_eq!(refreshes.len(), 2);
    assert_eq!(refreshes[0].channels, ["private-knowledge"]);

    app.get(format!("/knowledge/{}", source.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see("Refund policy")
        .assert_see("We refund to the original card.");

    app.get("/knowledge")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see_in_order(&["Knowledge", "1", "Refund policy", "1 passage", "Ready"]);

    Ok(())
}

#[laravel::test]
async fn files_are_uploaded_and_read(app: Application) -> laravel::Result<()> {
    let ai = app.swap(Ai::fake());
    let disk = storage::fake("local")?;
    let user = User::factory().create().await?;

    app.post("/knowledge")
        .acting_as(&user)
        .attach(
            "file",
            Upload::from_data("# Shipping\n\nWe ship worldwide in 3 days.\n", "shipping.md"),
        )
        .form([("kind", "file"), ("title", "")])
        .await
        .assert_redirect_contains("/knowledge/");

    let [source] = sources().await?.try_into().expect("one source");
    let path = source.path.clone().expect("a stored file");

    assert_eq!(source.title, "shipping.md");
    assert_eq!(
        (source.mime_type.as_deref(), source.status),
        (Some("text/markdown"), SourceStatus::Ready)
    );
    assert!(path.starts_with("knowledge/"));
    ai.assert_embedded(|embedded| embedded.inputs[0].contains("We ship worldwide in 3 days."));

    app.delete(format!("/knowledge/{}", source.id))
        .acting_as(&user)
        .await
        .assert_redirect_to("/knowledge");

    disk.assert_missing(&path).await;
    assert!(sources().await?.is_empty());
    assert_eq!(KnowledgeChunk::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn pages_are_fetched_and_named_after_their_title(app: Application) -> laravel::Result<()> {
    app.swap(Ai::fake());
    let http = client::fake().with(
        "93.184.215.14/help/shipping",
        client::response()
            .header("content-type", "text/html; charset=utf-8")
            .body("<html><head><title>Shipping | Acme</title></head><body><nav>Menu</nav><h1>Shipping</h1><p>Orders ship within 3 days.</p></body></html>"),
    );
    let user = User::factory().create().await?;

    app.post("/knowledge")
        .acting_as(&user)
        .form([("kind", "url"), ("url", PAGE)])
        .await
        .assert_redirect_contains("/knowledge/");

    let [source] = sources().await?.try_into().expect("one source");
    let [chunk] = source.chunks().get().await?.try_into().expect("one passage");

    assert_eq!(
        (source.title.as_str(), source.status),
        ("Shipping | Acme", SourceStatus::Ready)
    );
    assert!(chunk.content.contains("Orders ship within 3 days."));
    http.assert_sent(|request| request.url() == PAGE);

    Ok(())
}

#[laravel::test]
async fn pages_that_cant_be_read_are_marked_failed(app: Application) -> laravel::Result<()> {
    let ai = app.swap(Ai::fake());
    let http = client::fake().with("93.184.215.14/gone", 404).with(
        "93.184.215.14/hop",
        client::response()
            .status(302)
            .header("location", "http://169.254.169.254/latest/meta-data"),
    );
    let user = User::factory().create().await?;

    for url in [
        "http://93.184.215.14/gone",
        "http://127.0.0.1:5432/",
        "http://93.184.215.14/hop",
    ] {
        app.post("/knowledge")
            .acting_as(&user)
            .form([("kind", "url"), ("url", url)])
            .await
            .assert_redirect_contains("/knowledge/");
    }

    let errors: Vec<_> = sources()
        .await?
        .into_iter()
        .map(|source| (source.status, source.error.unwrap_or_default()))
        .collect();

    assert_eq!(
        errors,
        [
            (SourceStatus::Failed, "the page answered with 404 Not Found".to_owned()),
            (SourceStatus::Failed, "only public web pages can be fetched".to_owned()),
            // A redirect to the cloud's metadata service is refused too.
            (SourceStatus::Failed, "only public web pages can be fetched".to_owned()),
        ]
    );
    http.assert_not_sent(|request| request.url().contains("127.0.0.1") || request.url().contains("169.254"));
    ai.assert_nothing_embedded();

    let failed = &sources().await?[0];
    app.get(format!("/knowledge/{}", failed.id))
        .acting_as(&user)
        .await
        .assert_see("It couldn't be indexed")
        .assert_see("the page answered with 404 Not Found");

    Ok(())
}

#[laravel::test]
async fn sources_need_what_their_kind_reads(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/knowledge")
        .acting_as(&user)
        .form([("kind", "text"), ("title", "")])
        .await
        .assert_status(422)
        .assert_see("Add a source");

    app.post("/knowledge")
        .acting_as(&user)
        .attach("file", Upload::from_data("MZ", "setup.exe"))
        .form([("kind", "file")])
        .await
        .assert_status(422)
        .assert_see("Upload a PDF, text, Markdown, CSV, or HTML file.");

    app.post("/knowledge")
        .acting_as(&user)
        .form([("kind", "url"), ("url", "ftp://example.com/faq")])
        .await
        .assert_status(422);

    assert!(sources().await?.is_empty());
    app.get("/knowledge").await.assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn editing_or_reindexing_replaces_the_passages(app: Application) -> laravel::Result<()> {
    let ai = app.swap(Ai::fake());
    let user = User::factory().create().await?;
    let source = article("Hours", "We're open 9 to 5.").await?;

    app.put(format!("/knowledge/{}", source.id))
        .acting_as(&user)
        .form([("title", "Opening hours"), ("body", "We're open 8 to 6.")])
        .await
        .assert_redirect_to(format!("/knowledge/{}", source.id));

    let [chunk] = source.chunks().get().await?.try_into().expect("one passage");
    let source = KnowledgeSource::find(source.id).await?.expect("the source");
    assert_eq!(
        (source.title.as_str(), chunk.content.as_str()),
        ("Opening hours", "We're open 8 to 6.")
    );

    app.post(format!("/knowledge/{}/reindexes", source.id))
        .acting_as(&user)
        .await
        .assert_session_has("notice", "Indexing again.");

    assert_eq!(source.chunks().count().await?, 1);
    assert_eq!(ai.embedded().len(), 3);

    Ok(())
}

#[laravel::test]
async fn search_finds_passages_by_words_and_by_meaning(app: Application) -> laravel::Result<()> {
    app.swap(Ai::fake().embed_using(embed_by_topic));
    article("Refund policy", "Refunds take five business days.").await?;
    article("Shipping", "Orders ship worldwide within three days.").await?;

    let by_meaning = knowledge::search("Can I get my money back?", 5).await?;
    let by_words = knowledge::search("worldwide", 5).await?;
    let blank = knowledge::search("  ", 5).await?;

    assert_eq!(by_meaning[0].title, "Refund policy");
    assert_eq!(by_words[0].title, "Shipping");
    assert!(blank.is_empty());

    Ok(())
}

#[laravel::test]
async fn search_falls_back_to_words_when_embeddings_fail(app: Application) -> laravel::Result<()> {
    app.swap(Ai::fake().embed_using(embed_by_topic));
    article("Shipping", "Orders ship worldwide within three days.").await?;
    // The live service, with an OpenAI key the fake API refuses.
    app.swap(Ai::new());
    let _http = client::fake().with("api.openai.com/*", 401);

    let passages = knowledge::search("Do you ship worldwide?", 5).await?;

    assert_eq!(passages.len(), 1);
    assert_eq!(passages[0].title, "Shipping");

    Ok(())
}

#[laravel::test]
async fn the_assistant_reads_passages_with_their_sources(app: Application) -> laravel::Result<()> {
    app.swap(Ai::fake().embed_using(embed_by_topic));
    article("Refund policy", "Refunds take five business days.").await?;

    let found = SearchKnowledge
        .handle(KnowledgeQuery {
            query: "refund timing".into(),
        })
        .await?;
    let nothing = SearchKnowledge.handle(KnowledgeQuery { query: "zebra".into() }).await?;

    assert_eq!(found, "[1] Refund policy\nRefunds take five business days.");
    assert_eq!(nothing, "The knowledge base has nothing on this.");

    Ok(())
}

#[laravel::test]
async fn the_knowledge_page_tries_a_search(app: Application) -> laravel::Result<()> {
    app.swap(Ai::fake().embed_using(embed_by_topic));
    let user = User::factory().create().await?;
    article("Refund policy", "Refunds take five business days.").await?;

    app.get("/knowledge?q=refunds")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see_in_order(&["Try a search", "1. Refund policy", "Refunds take five business days."]);

    app.get("/knowledge?q=zebra")
        .acting_as(&user)
        .await
        .assert_see("Nothing in the knowledge base matches “zebra”.");

    Ok(())
}
