use std::{sync::OnceLock, time::Duration};

use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::{redirect::Policy, Client, Response};
use scraper::{Html, Selector};
use url::Url;

#[derive(Default, serde::Serialize)]
pub struct Metadata {
    title: String,
    icon: String,
}

fn client() -> Option<&'static Client> {
    static CLIENT: OnceLock<Option<Client>> = OnceLock::new();
    CLIENT.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
        Client::builder()
            .timeout(Duration::from_millis(2500))
            .referer(false)
            .redirect(Policy::custom(|attempt| {
                if attempt.previous().len() < 5 && super::web_url(attempt.url()) {
                    attempt.follow()
                } else {
                    attempt.stop()
                }
            }))
            .build()
            .ok()
    }).as_ref()
}

async fn read_body(mut response: Response, limit: usize) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    while data.len() < limit {
        let Some(chunk) = response.chunk().await.ok()? else { break; };
        data.extend_from_slice(&chunk[..chunk.len().min(limit - data.len())]);
    }
    Some(data)
}

fn page_details(body: &[u8], page: &Url) -> (String, Option<Url>) {
    let markup = String::from_utf8_lossy(body);
    let html = Html::parse_document(&markup);
    let title = html.select(&Selector::parse("title").expect("valid title selector"))
        .next()
        .map(|element| element.text().collect::<String>().split_whitespace()
            .collect::<Vec<_>>().join(" ").chars().take(160).collect())
        .unwrap_or_default();
    let base = html.select(&Selector::parse("base[href]").expect("valid base selector"))
        .find_map(|node| page.join(node.value().attr("href")?).ok())
        .filter(super::web_url)
        .unwrap_or_else(|| page.clone());
    let icon = html.select(&Selector::parse("link[rel][href]").expect("valid icon selector"))
        .filter(|link| link.value().attr("rel").is_some_and(|rel|
            rel.split_ascii_whitespace().any(|token| token.eq_ignore_ascii_case("icon") ||
                token.eq_ignore_ascii_case("apple-touch-icon"))))
        .find_map(|link| base.join(link.value().attr("href")?).ok().filter(super::web_url));
    (title, icon)
}

pub(crate) fn image_data(bytes: &[u8]) -> Option<String> {
    let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") { "image/png" }
        else if bytes.starts_with(b"\0\0\x01\0") { "image/x-icon" }
        else if bytes.starts_with(b"\xff\xd8\xff") { "image/jpeg" }
        else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") { "image/gif" }
        else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") { "image/webp" }
        else { return None; };
    Some(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

pub async fn fetch(mut page: Url) -> Metadata {
    let Some(client) = client() else { return Metadata::default(); };
    page.set_fragment(None);
    let mut metadata = Metadata::default();
    let mut icon = None;
    if let Ok(response) = client.get(page.clone()).send().await.and_then(Response::error_for_status) {
        page = response.url().clone();
        if let Some(body) = read_body(response, 384 * 1024).await {
            (metadata.title, icon) = page_details(&body, &page);
        }
    }
    if let Some(mut url) = icon.or_else(|| page.join("/favicon.ico").ok()) {
        url.set_fragment(None);
        if let Ok(response) = client.get(url).send().await.and_then(Response::error_for_status) {
            if let Some(bytes) = read_body(response, 32 * 1024 + 1).await {
                if bytes.len() <= 32 * 1024 {
                    metadata.icon = image_data(&bytes).unwrap_or_default();
                }
            }
        }
    }
    metadata
}
