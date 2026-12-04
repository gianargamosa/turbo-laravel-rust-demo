use std::net::IpAddr;

use laravel::http::UploadedFile;
use laravel::http::client::{self, reqwest};
use laravel::prelude::*;
use laravel::storage;
use laravel::validation::{Field, InputValue, RuleError, ValidationRule};

use crate::i18n::t;
use crate::models::{KnowledgeSource, SourceKind};

/// The files a source may be, for the upload form.
pub const SUPPORTED_FILES: &str = "PDF, text, Markdown, CSV, or HTML";

/// The largest file or page that's read.
const MAX_BYTES: usize = 20 * 1024 * 1024;

/// A source's text, and for a page added without a title, the page's own.
pub struct Document {
    pub title: Option<String>,
    pub text: String,
}

pub async fn read(source: &KnowledgeSource) -> laravel::Result<Document> {
    match source.kind {
        SourceKind::Text => Ok(Document {
            title: None,
            text: source.body.clone().unwrap_or_default(),
        }),
        SourceKind::File => {
            let path = source
                .path
                .as_deref()
                .ok_or_else(|| laravel::Error::msg("the file is missing"))?;
            let bytes = storage::get_with_limit(path, MAX_BYTES as u64).await?;
            let mime_type = source.mime_type.as_deref().unwrap_or("text/plain");

            Ok(Document {
                title: None,
                text: text(&bytes, mime_type).await?,
            })
        }
        SourceKind::Url => {
            let url = source
                .url
                .as_deref()
                .ok_or_else(|| laravel::Error::msg("the URL is missing"))?;
            let page = fetch(url).await?;
            let mime_type = page.header("content-type").unwrap_or("text/html").to_owned();
            let bytes = page.bytes();

            if bytes.len() > MAX_BYTES {
                return Err(laravel::Error::msg("the page is larger than 20 MB"));
            }

            Ok(Document {
                // A page added without a title was given its URL as one.
                title: (source.title == url)
                    .then(|| mime_type.starts_with("text/html").then(|| html_title(bytes)).flatten())
                    .flatten(),
                text: text(bytes, &mime_type).await?,
            })
        }
    }
}

/// The text of a file of type `mime_type`.
async fn text(bytes: &[u8], mime_type: &str) -> laravel::Result<String> {
    let mime_type = mime_type.split(';').next().unwrap_or_default().trim();

    match mime_type {
        "application/pdf" => {
            let bytes = bytes.to_vec();
            let text = laravel::task::spawn_blocking(move || pdf_extract::extract_text_from_mem(&bytes)).await?;

            text.map_err(|error| laravel::Error::msg(format!("the PDF couldn't be read: {error}")))
        }
        "text/html" | "application/xhtml+xml" => html2text::from_read(bytes, 10_000)
            .map_err(|error| laravel::Error::msg(format!("the page couldn't be read: {error}"))),
        _ if mime_type.starts_with("text/") => Ok(String::from_utf8_lossy(bytes).into_owned()),
        _ => Err(laravel::Error::msg(format!("{mime_type} files can't be read"))),
    }
}

/// Fetch a public web page, following up to five redirects, each checked like the first URL.
async fn fetch(url: &str) -> laravel::Result<client::Response> {
    let mut url = parse(url)?;

    for _ in 0..=5 {
        ensure_public(&url).await?;

        let response = client::get(url.as_str())
            .timeout(30.seconds())
            .configure_transport(|transport| transport.redirect(reqwest::redirect::Policy::none()))
            .await?;

        if response.redirect()
            && let Some(location) = response.header("location")
        {
            url = url
                .join(location)
                .map_err(|_| laravel::Error::msg("the page redirected to an invalid URL"))?;
            continue;
        }

        if !response.successful() {
            return Err(laravel::Error::msg(format!(
                "the page answered with {}",
                response.status()
            )));
        }

        return Ok(response);
    }

    Err(laravel::Error::msg("the page redirected too many times"))
}

fn parse(url: &str) -> laravel::Result<reqwest::Url> {
    let url = reqwest::Url::parse(url).map_err(|_| laravel::Error::msg("the URL is invalid"))?;

    match url.scheme() {
        "http" | "https" => Ok(url),
        _ => Err(laravel::Error::msg("only http and https URLs can be fetched")),
    }
}

/// Refuse URLs that reach the server's own network, such as `localhost`, private addresses, or a
/// cloud's metadata service, since anyone signed in may add a URL for the server to fetch.
async fn ensure_public(url: &reqwest::Url) -> laravel::Result<()> {
    let refused = || laravel::Error::msg("only public web pages can be fetched");
    let host = url.host_str().ok_or_else(refused)?;
    let port = url.port_or_known_default().unwrap_or(80);
    let addresses: Vec<IpAddr> = match host.trim_matches(['[', ']']).parse::<IpAddr>() {
        Ok(address) => vec![address],
        Err(_) => tokio::net::lookup_host((host, port))
            .await
            .map_err(|_| laravel::Error::msg(format!("{host} couldn't be found")))?
            .map(|address| address.ip())
            .collect(),
    };

    match !addresses.is_empty() && addresses.iter().all(is_public) {
        true => Ok(()),
        false => Err(refused()),
    }
}

fn is_public(address: &IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => {
            let [a, b, ..] = address.octets();

            !(address.is_private()
                || address.is_loopback()
                || address.is_link_local()
                || address.is_unspecified()
                || address.is_broadcast()
                || address.is_multicast()
                || address.is_documentation()
                || a == 0
                // Carrier-grade NAT, 100.64.0.0/10.
                || (a == 100 && (64..128).contains(&b)))
        }
        IpAddr::V6(address) => match address.to_ipv4_mapped() {
            Some(mapped) => is_public(&IpAddr::V4(mapped)),
            None => {
                let first = address.segments()[0];

                !(address.is_loopback()
                    || address.is_unspecified()
                    || address.is_multicast()
                    // Unique local, fc00::/7, and link local, fe80::/10.
                    || (first & 0xfe00) == 0xfc00
                    || (first & 0xffc0) == 0xfe80)
            }
        },
    }
}

/// The text of the page's `<title>`, if it has one.
fn html_title(html: &[u8]) -> Option<String> {
    let html = String::from_utf8_lossy(html);
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let start = start + lower[start..].find('>')? + 1;
    let end = start + lower[start..].find("</title>")?;
    let title = html2text::from_read(html[start..end].as_bytes(), 10_000).ok()?;
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");

    (!title.is_empty()).then(|| title.chars().take(255).collect())
}

/// What a source may be uploaded as: PDFs, known by their contents, and text formats, which have
/// no signature, by their extension.
pub fn file_type(file: &UploadedFile) -> Option<&'static str> {
    if file.content_type() == Some("application/pdf") {
        return Some("application/pdf");
    }

    match file.client_extension()?.to_ascii_lowercase().as_str() {
        "txt" => Some("text/plain"),
        "md" | "markdown" => Some("text/markdown"),
        "csv" => Some("text/csv"),
        "html" | "htm" => Some("text/html"),
        _ => None,
    }
}

/// Accepts files a source may be uploaded as: see [`file_type`].
pub struct KnowledgeFile;

impl ValidationRule for KnowledgeFile {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let valid = match field.value {
            None | Some(InputValue::Null) => true,
            Some(value) => value.as_file().and_then(file_type).is_some(),
        };

        match valid {
            true => Ok(()),
            false => Err(field.reject(t!("knowledge.errors.file_type", types = SUPPORTED_FILES))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{html_title, is_public};

    #[test]
    fn only_public_addresses_are_fetched() {
        for address in ["93.184.215.14", "2606:4700::1111"] {
            assert!(is_public(&address.parse().unwrap()), "{address}");
        }

        for address in [
            "127.0.0.1",
            "10.0.0.8",
            "172.16.4.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.100.100.200",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(!is_public(&address.parse().unwrap()), "{address}");
        }
    }

    #[test]
    fn pages_have_titles() {
        assert_eq!(
            html_title(b"<html><head><TITLE>\n Refund  policy &amp; FAQ </title>").as_deref(),
            Some("Refund policy & FAQ")
        );
        assert_eq!(html_title(b"<p>No title</p>"), None);
    }
}
