//! Image generation (the `image` model capability) through OpenAI-style Images APIs: OpenAI
//! (`/images/generations`, edits at `/images/edits`), OpenRouter (`/images` with
//! `input_references`) and Gemini's OpenAI compatibility layer. Which API a provider speaks comes
//! from its manifest's `images:` entry; a provider without one can't generate images.

use base64::Engine as _;
use nasaq_domain::{Usage, Value};
use nasaq_providers::{Connection, ImagesSpec};
use serde_json::json;

use crate::{GatewayError, status_error};

/// The most pictures one request may ask for.
pub const MAX_IMAGES: u8 = 4;

/// A picture sent with the prompt: something to edit or a reference to follow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputImage {
    /// `image/png`, `image/jpeg`, …
    pub media_type: String,
    /// The file's bytes.
    pub data: Vec<u8>,
}

/// What to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRequest {
    /// The description of the picture.
    pub prompt: String,
    /// `WIDTHxHEIGHT` (`1024x1024`); `None` lets the provider choose.
    pub size: Option<String>,
    /// How many pictures, 1 to [`MAX_IMAGES`].
    pub n: u8,
    /// Pictures to edit or follow; only some providers take them (see `ImagesSpec`).
    pub input_images: Vec<InputImage>,
}

impl ImageRequest {
    /// A request for one picture of `prompt` at the provider's default size.
    pub fn new(prompt: impl Into<String>) -> Self {
        Self { prompt: prompt.into(), size: None, n: 1, input_images: Vec::new() }
    }
}

/// One picture the model made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedImage {
    /// `image/png`, `image/jpeg`, `image/webp`, …; `application/octet-stream` when unknown.
    pub media_type: String,
    /// The file's bytes.
    pub data: Vec<u8>,
}

/// The reply to an [`ImageRequest`].
#[derive(Debug, Clone, PartialEq)]
pub struct ImageResult {
    /// The pictures, at least one.
    pub images: Vec<GeneratedImage>,
    /// Tokens, when the provider reports them (zero otherwise).
    pub usage: Usage,
    /// The prompt the provider actually used, when it rewrote it.
    pub revised_prompt: Option<String>,
    /// The charge in USD, when the provider reports it (OpenRouter's `usage.cost`).
    pub cost_usd: Option<f64>,
}

/// Generate pictures with `model` on `conn`. Fails with [`GatewayError::ImagesUnsupported`] when the
/// provider has no image API, and [`GatewayError::ContentPolicy`] when its safety system refuses.
pub async fn generate_image(
    http: &reqwest::Client,
    conn: &Connection<'_>,
    model: &str,
    req: ImageRequest,
) -> Result<ImageResult, GatewayError> {
    let Some(spec) = conn.manifest.images.as_ref() else {
        return Err(GatewayError::ImagesUnsupported(conn.manifest.display_name.clone()));
    };
    let (path, body) = request(spec, model, &req)?;
    let resp = conn
        .authorize(http.post(format!("{}{path}", conn.base_url)))
        .json(&body)
        .send()
        .await
        .map_err(|e| GatewayError::Network(e.to_string()))?;
    let status = resp.status().as_u16();
    let text = resp.text().await.map_err(|e| GatewayError::Network(e.to_string()))?;
    if !(200..300).contains(&status) {
        return Err(error_for(status, &text));
    }
    let v: Value = serde_json::from_str(&text)
        .map_err(|e| GatewayError::Protocol(format!("the image reply isn't JSON ({e}): {}", cut(&text))))?;
    if v.get("error").is_some_and(|e| !e.is_null()) {
        return Err(error_for(status, &text));
    }
    let reply = decode(&v)?;
    let mut images = Vec::with_capacity(reply.items.len());
    for item in reply.items {
        images.push(match item {
            Item::Inline(image) => image,
            Item::Url { url, media_type } => download(http, &url, media_type).await?,
        });
    }
    Ok(ImageResult { images, usage: reply.usage, revised_prompt: reply.revised_prompt, cost_usd: reply.cost_usd })
}

/// The endpoint path and JSON body for `req`.
fn request<'a>(spec: &'a ImagesSpec, model: &str, req: &ImageRequest) -> Result<(&'a str, Value), GatewayError> {
    if !(1..=MAX_IMAGES).contains(&req.n) {
        return Err(GatewayError::InvalidRequest(format!("ask for 1 to {MAX_IMAGES} images, not {}", req.n)));
    }
    if req.prompt.trim().is_empty() {
        return Err(GatewayError::InvalidRequest("the image prompt is empty".into()));
    }
    let mut body = json!({ "model": model, "prompt": req.prompt, "n": req.n });
    if let Some(size) = &req.size {
        body["size"] = json!(size);
    }
    if let Some(format) = &spec.response_format {
        body["response_format"] = json!(format);
    }
    let mut path = spec.path.as_str();
    if !req.input_images.is_empty() {
        let urls = req.input_images.iter().map(data_url);
        if spec.input_references {
            body["input_references"] =
                urls.map(|url| json!({ "type": "image_url", "image_url": { "url": url } })).collect();
        } else if let Some(edits) = &spec.edits_path {
            body["images"] = urls.map(|url| json!({ "image_url": url })).collect();
            path = edits;
        } else {
            return Err(GatewayError::InvalidRequest(
                "this provider can't take input images for image generation".into(),
            ));
        }
    }
    Ok((path, body))
}

fn data_url(image: &InputImage) -> String {
    format!("data:{};base64,{}", image.media_type, base64::engine::general_purpose::STANDARD.encode(&image.data))
}

/// A picture in the reply: inline bytes, or a link to fetch.
#[derive(Debug, PartialEq)]
enum Item {
    Inline(GeneratedImage),
    Url { url: String, media_type: Option<String> },
}

#[derive(Debug, PartialEq)]
struct Reply {
    items: Vec<Item>,
    usage: Usage,
    revised_prompt: Option<String>,
    cost_usd: Option<f64>,
}

/// Read an Images API reply: `data[]` with `b64_json` or `url`, plus `media_type` (OpenRouter) or
/// a top-level `output_format` (OpenAI), `revised_prompt`, and `usage` in either naming.
fn decode(v: &Value) -> Result<Reply, GatewayError> {
    let format_type = v["output_format"].as_str().map(format_media_type);
    let mut items = Vec::new();
    let mut revised_prompt = None;
    for d in v["data"].as_array().map(Vec::as_slice).unwrap_or_default() {
        let declared = d["media_type"].as_str().map(str::to_string).or_else(|| format_type.clone());
        if revised_prompt.is_none() {
            revised_prompt = d["revised_prompt"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
        }
        if let Some(b64) = d["b64_json"].as_str().filter(|s| !s.is_empty()) {
            items.push(Item::Inline(from_base64(b64, declared)?));
        } else if let Some(url) = d["url"].as_str().filter(|s| !s.is_empty()) {
            if let Some(rest) = url.strip_prefix("data:") {
                items.push(Item::Inline(from_base64(rest, declared)?));
            } else {
                items.push(Item::Url { url: url.to_string(), media_type: declared });
            }
        }
    }
    if items.is_empty() {
        return Err(GatewayError::Protocol(format!(
            "the reply has no images (the provider may have filtered them): {}",
            cut(&v.to_string())
        )));
    }
    let u = &v["usage"];
    let count = |a: &str, b: &str| u[a].as_u64().or_else(|| u[b].as_u64()).unwrap_or(0);
    let usage = Usage {
        input_tokens: count("input_tokens", "prompt_tokens"),
        output_tokens: count("output_tokens", "completion_tokens"),
        cached_input_tokens: u["prompt_tokens_details"]["cached_tokens"]
            .as_u64()
            .or_else(|| u["input_tokens_details"]["cached_tokens"].as_u64())
            .unwrap_or(0),
        cache_write_input_tokens: 0,
        cache_reported: u["prompt_tokens_details"]["cached_tokens"].is_u64()
            || u["input_tokens_details"]["cached_tokens"].is_u64(),
    };
    Ok(Reply { items, usage, revised_prompt, cost_usd: u["cost"].as_f64() })
}

/// Decode base64 (or the part after `data:<type>;base64,`) into a picture.
fn from_base64(text: &str, declared: Option<String>) -> Result<GeneratedImage, GatewayError> {
    let (declared, payload) = match text.split_once(";base64,") {
        Some((ty, rest)) if !ty.contains(char::is_whitespace) && ty.contains('/') => (Some(ty.to_string()), rest),
        _ => (declared, text),
    };
    let clean: String = payload.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let data = base64::engine::general_purpose::STANDARD
        .decode(clean.as_bytes())
        .map_err(|e| GatewayError::Protocol(format!("an image in the reply isn't valid base64: {e}")))?;
    let media_type = declared.or_else(|| sniff(&data).map(str::to_string)).unwrap_or_else(unknown_type);
    Ok(GeneratedImage { media_type, data })
}

/// Fetch a picture the provider returned as a link (no API key: the link is signed or public).
async fn download(http: &reqwest::Client, url: &str, declared: Option<String>) -> Result<GeneratedImage, GatewayError> {
    let resp = http.get(url).send().await.map_err(|e| GatewayError::Network(e.to_string()))?;
    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(status_error(status, &format!("downloading a generated image: {text}")));
    }
    let header = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(';').next().unwrap_or(v).trim().to_string())
        .filter(|t| t.starts_with("image/"));
    let data = resp.bytes().await.map_err(|e| GatewayError::Network(e.to_string()))?.to_vec();
    let media_type = declared.or(header).or_else(|| sniff(&data).map(str::to_string)).unwrap_or_else(unknown_type);
    Ok(GeneratedImage { media_type, data })
}

/// The error for a failed call: a content-policy refusal when the body says so, else by status.
fn error_for(status: u16, text: &str) -> GatewayError {
    let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let err = &v["error"];
    // OpenAI: 400 `moderation_blocked` (`content_policy_violation` on older models).
    // OpenRouter: 403 with `metadata.reasons` / `flagged_input` from the moderation check.
    let code = err["code"].as_str().unwrap_or("");
    let refused = matches!(code, "moderation_blocked" | "content_policy_violation")
        || err["metadata"]["reasons"].is_array()
        || err["metadata"]["flagged_input"].is_string();
    if refused {
        let mut msg = err["message"].as_str().unwrap_or("blocked by the provider's safety system").to_string();
        let reasons = err["moderation_details"]["categories"].as_array().or(err["metadata"]["reasons"].as_array());
        let reasons: Vec<&str> = reasons.into_iter().flatten().filter_map(Value::as_str).collect();
        if !reasons.is_empty() {
            msg.push_str(&format!(" ({})", reasons.join(", ")));
        }
        return GatewayError::ContentPolicy(msg);
    }
    if (200..300).contains(&status) {
        return GatewayError::Provider(status, cut(text));
    }
    status_error(status, text)
}

/// `png` → `image/png`, for OpenAI's `output_format`.
fn format_media_type(format: &str) -> String {
    match format {
        "jpeg" | "jpg" => "image/jpeg".into(),
        "svg" => "image/svg+xml".into(),
        other => format!("image/{other}"),
    }
}

/// The type of a picture from its first bytes.
fn sniff(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if data.starts_with(b"GIF8") {
        Some("image/gif")
    } else if data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some("image/webp")
    } else if data.starts_with(b"<svg") || data.starts_with(b"<?xml") {
        Some("image/svg+xml")
    } else {
        None
    }
}

fn unknown_type() -> String {
    "application/octet-stream".into()
}

fn cut(text: &str) -> String {
    text.chars().take(300).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nasaq_providers::Registry;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfake-png-body";
    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];

    fn b64(bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    /// One HTTP request the fake server received.
    struct Seen {
        line: String,
        headers: String,
        body: Value,
    }

    type Answer = (u16, &'static str, Vec<u8>);

    /// A fake HTTP server on 127.0.0.1 that answers each connection with the next scripted
    /// `(status, content type, body)` and reports what it was sent.
    fn fake(answers: Vec<Answer>) -> (String, mpsc::Receiver<Seen>) {
        fake_with(|_| answers)
    }

    /// [`fake`] with answers that can name the server's own URL.
    fn fake_with(make: impl FnOnce(&str) -> Vec<Answer>) -> (String, mpsc::Receiver<Seen>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let url = format!("http://{}", listener.local_addr().expect("addr"));
        let answers = make(&url);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for (status, ty, reply) in answers {
                let Ok((mut sock, _)) = listener.accept() else { return };
                let mut buf = Vec::new();
                let (head, len) = loop {
                    let mut chunk = [0u8; 16384];
                    let n = sock.read(&mut chunk).unwrap_or(0);
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf).to_string();
                    if let Some(i) = text.find("\r\n\r\n") {
                        let len: usize = text[..i]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if buf.len() >= i + 4 + len || n == 0 {
                            break (text[..i].to_string(), (i + 4, len));
                        }
                    } else if n == 0 {
                        return;
                    }
                };
                let body = serde_json::from_slice(&buf[len.0..len.0 + len.1]).unwrap_or(Value::Null);
                let (line, headers) = head.split_once("\r\n").unwrap_or((&head, ""));
                let _ = tx.send(Seen { line: line.to_string(), headers: headers.to_ascii_lowercase(), body });
                let reason = if status == 200 { "OK" } else { "Error" };
                let head = format!(
                    "HTTP/1.1 {status} {reason}\r\ncontent-type: {ty}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    reply.len()
                );
                let _ = sock.write_all(head.as_bytes());
                let _ = sock.write_all(&reply);
            }
        });
        (url, rx)
    }

    fn json_answer(status: u16, v: Value) -> (u16, &'static str, Vec<u8>) {
        (status, "application/json", v.to_string().into_bytes())
    }

    async fn call(provider: &str, url: &str, model: &str, req: ImageRequest) -> Result<ImageResult, GatewayError> {
        let manifest = Registry::builtin().get(provider).expect("manifest");
        let conn = Connection::new(manifest, Some(url), Some("test-key".into())).expect("connection");
        generate_image(&reqwest::Client::new(), &conn, model, req).await
    }

    #[tokio::test]
    async fn openai_generation_sends_the_documented_fields_and_decodes_base64() {
        let (url, seen) = fake(vec![json_answer(
            200,
            json!({
                "created": 1, "output_format": "png", "size": "1024x1024",
                "data": [{ "b64_json": b64(PNG) }, { "b64_json": b64(PNG) }],
                "usage": { "input_tokens": 12, "output_tokens": 4160, "total_tokens": 4172,
                           "input_tokens_details": { "text_tokens": 12, "image_tokens": 0 } }
            }),
        )]);
        let req = ImageRequest { size: Some("1024x1024".into()), n: 2, ..ImageRequest::new("a white circle on green") };
        let out = call("openai", &url, "gpt-image-2.6-flare", req).await.unwrap();
        let s = seen.recv().unwrap();
        assert_eq!(s.line, "POST /images/generations HTTP/1.1");
        assert!(s.headers.contains("authorization: bearer test-key"), "{}", s.headers);
        assert_eq!(
            s.body,
            json!({ "model": "gpt-image-2.6-flare", "prompt": "a white circle on green", "n": 2, "size": "1024x1024" })
        );
        assert!(s.body.get("response_format").is_none(), "GPT image models reject response_format");
        assert_eq!(out.images.len(), 2);
        assert_eq!(out.images[0], GeneratedImage { media_type: "image/png".into(), data: PNG.to_vec() });
        assert_eq!(
            out.usage,
            Usage {
                input_tokens: 12,
                output_tokens: 4160,
                cached_input_tokens: 0,
                cache_write_input_tokens: 0,
                cache_reported: false
            }
        );
        assert_eq!(out.revised_prompt, None);
        assert_eq!(out.cost_usd, None);
    }

    #[tokio::test]
    async fn openai_input_images_go_to_the_edits_endpoint_as_data_urls() {
        let (url, seen) = fake(vec![json_answer(200, json!({ "data": [{ "b64_json": b64(JPEG) }] }))]);
        let req = ImageRequest {
            input_images: vec![InputImage { media_type: "image/png".into(), data: PNG.to_vec() }],
            ..ImageRequest::new("make it blue")
        };
        let out = call("openai", &url, "gpt-image-2", req).await.unwrap();
        let s = seen.recv().unwrap();
        assert_eq!(s.line, "POST /images/edits HTTP/1.1");
        assert_eq!(s.body["images"], json!([{ "image_url": format!("data:image/png;base64,{}", b64(PNG)) }]));
        assert_eq!(out.images[0].media_type, "image/jpeg", "sniffed when the reply doesn't say");
    }

    #[tokio::test]
    async fn openrouter_sends_input_references_and_reads_media_type_and_cost() {
        let (url, seen) = fake(vec![json_answer(
            200,
            json!({
                "created": 1,
                "data": [{ "b64_json": b64(JPEG), "media_type": "image/jpeg" }],
                "usage": { "prompt_tokens": 9, "completion_tokens": 4175, "total_tokens": 4184, "cost": 0.04 }
            }),
        )]);
        let req = ImageRequest {
            input_images: vec![InputImage { media_type: "image/jpeg".into(), data: JPEG.to_vec() }],
            ..ImageRequest::new("same, at night")
        };
        let out = call("openrouter", &url, "vendor/image-model", req).await.unwrap();
        let s = seen.recv().unwrap();
        assert_eq!(s.line, "POST /images HTTP/1.1");
        assert_eq!(
            s.body["input_references"],
            json!([{ "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{}", b64(JPEG)) } }])
        );
        assert!(s.body.get("images").is_none());
        assert_eq!(out.images[0], GeneratedImage { media_type: "image/jpeg".into(), data: JPEG.to_vec() });
        assert_eq!(out.usage.input_tokens, 9);
        assert_eq!(out.usage.output_tokens, 4175);
        assert_eq!(out.cost_usd, Some(0.04));
    }

    #[tokio::test]
    async fn gemini_asks_for_base64_and_links_are_downloaded() {
        let (url, seen) = fake_with(|url| {
            vec![
                json_answer(200, json!({ "data": [{ "url": format!("{url}/files/a"), "revised_prompt": "a dog" }] })),
                (200, "image/webp", b"RIFF\0\0\0\0WEBPdata".to_vec()),
            ]
        });
        let out = call("google", &url, "gemini-3.1-flash-image", ImageRequest::new("a sheepadoodle")).await.unwrap();
        let s = seen.recv().unwrap();
        assert_eq!(s.line, "POST /images/generations HTTP/1.1");
        assert_eq!(s.body["response_format"], "b64_json");
        let download = seen.recv().unwrap();
        assert_eq!(download.line, "GET /files/a HTTP/1.1");
        assert!(!download.headers.contains("authorization"), "the key isn't sent to the download link");
        assert_eq!(
            out.images,
            [GeneratedImage { media_type: "image/webp".into(), data: b"RIFF\0\0\0\0WEBPdata".to_vec() }]
        );
        assert_eq!(out.revised_prompt.as_deref(), Some("a dog"));
    }

    #[tokio::test]
    async fn a_bad_key_is_an_auth_error() {
        let (url, _seen) = fake(vec![json_answer(
            401,
            json!({ "error": { "message": "Incorrect API key", "code": "invalid_api_key" } }),
        )]);
        let err = call("openai", &url, "gpt-image-2", ImageRequest::new("x")).await.unwrap_err();
        assert_eq!(err, GatewayError::Auth(401));
    }

    #[tokio::test]
    async fn a_moderation_block_is_a_content_policy_error() {
        let (url, _seen) = fake(vec![json_answer(
            400,
            json!({ "error": { "type": "image_generation_user_error", "code": "moderation_blocked",
                               "message": "Your request was rejected by the safety system.",
                               "moderation_details": { "moderation_stage": "input", "categories": ["harassment"] } } }),
        )]);
        let err = call("openai", &url, "gpt-image-2", ImageRequest::new("x")).await.unwrap_err();
        assert_eq!(
            err,
            GatewayError::ContentPolicy("Your request was rejected by the safety system. (harassment)".into())
        );
        assert!(!err.is_transient());

        // OpenRouter flags with HTTP 403, which must not read as a bad key.
        let (url, _seen) = fake(vec![json_answer(
            403,
            json!({ "error": { "code": 403, "message": "Input was flagged",
                               "metadata": { "reasons": ["violence"], "flagged_input": "x", "provider_name": "p", "model_slug": "m" } } }),
        )]);
        let err = call("openrouter", &url, "vendor/image-model", ImageRequest::new("x")).await.unwrap_err();
        assert_eq!(err, GatewayError::ContentPolicy("Input was flagged (violence)".into()));
    }

    #[tokio::test]
    async fn a_reply_without_images_is_a_protocol_error() {
        let (url, _seen) = fake(vec![
            json_answer(200, json!({ "created": 1, "data": [] })),
            (200, "text/html", b"<html>not json</html>".to_vec()),
            (200, "application/json", br#"{"data":[{"b64_json":"%%% not base64"}]}"#.to_vec()),
        ]);
        for _ in 0..3 {
            let err = call("openai", &url, "gpt-image-2", ImageRequest::new("x")).await.unwrap_err();
            assert!(matches!(err, GatewayError::Protocol(_)), "{err:?}");
        }
    }

    #[tokio::test]
    async fn anthropic_cannot_generate_images() {
        // No server: the error comes before any network call.
        let err = call("anthropic", "http://127.0.0.1:9", "claude-opus-5-5", ImageRequest::new("x")).await.unwrap_err();
        assert_eq!(err, GatewayError::ImagesUnsupported("Anthropic".into()));
        assert!(err.to_string().contains("can't generate images"));
    }

    #[test]
    fn requests_are_checked_before_sending() {
        let google = Registry::builtin().get("google").unwrap().images.clone().unwrap();
        for n in [0, MAX_IMAGES + 1] {
            let req = ImageRequest { n, ..ImageRequest::new("x") };
            assert!(matches!(request(&google, "m", &req), Err(GatewayError::InvalidRequest(_))));
        }
        assert!(matches!(request(&google, "m", &ImageRequest::new("  ")), Err(GatewayError::InvalidRequest(_))));
        let edit = ImageRequest {
            input_images: vec![InputImage { media_type: "image/png".into(), data: PNG.to_vec() }],
            ..ImageRequest::new("x")
        };
        assert!(matches!(request(&google, "m", &edit), Err(GatewayError::InvalidRequest(_))), "no edits on Gemini");
    }

    #[test]
    fn data_urls_and_formats_decode() {
        let image = from_base64(&format!("image/gif;base64,{}", b64(b"GIF89a")), None).unwrap();
        assert_eq!(image.media_type, "image/gif");
        let reply = decode(&json!({ "data": [{ "url": format!("data:image/png;base64,{}", b64(PNG)) }] })).unwrap();
        assert_eq!(reply.items, [Item::Inline(GeneratedImage { media_type: "image/png".into(), data: PNG.to_vec() })]);
        let reply = decode(&json!({ "output_format": "jpeg", "data": [{ "b64_json": b64(b"??") }] })).unwrap();
        assert!(matches!(&reply.items[0], Item::Inline(i) if i.media_type == "image/jpeg"));
        let reply = decode(&json!({ "data": [{ "b64_json": b64(b"??") }] })).unwrap();
        assert!(matches!(&reply.items[0], Item::Inline(i) if i.media_type == "application/octet-stream"));
    }
}
