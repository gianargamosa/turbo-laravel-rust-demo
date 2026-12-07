use laravel::prelude::*;
use laravel::view::View;
use serde::Deserialize;

use crate::i18n;

/// The blog's articles, by the slug in their URL. Each is written in Markdown, once per locale, in
/// `resources/blog/`.
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
pub enum Article {
    ThreatDetection,
}

impl Article {
    fn key(self) -> &'static str {
        match self {
            Self::ThreatDetection => "threat_detection",
        }
    }

    fn body(self, locale: &str) -> &'static str {
        match (self, locale) {
            (Self::ThreatDetection, "ko") => include_str!("../../../resources/blog/threat-detection.ko.md"),
            (Self::ThreatDetection, _) => include_str!("../../../resources/blog/threat-detection.en.md"),
        }
    }
}

pub async fn show(Params(article): Params<Article>) -> View {
    view(
        "blog.show",
        data! { article => article.key(), body => article.body(&i18n::locale()) },
    )
}
