//! image_view: let the model look at a picture in the workspace.

use base64::Engine;
use futures_util::future::BoxFuture;
use nasaq_domain::{Capability, Part, Subject, ToolSpec, Value};
use serde_json::json;

use crate::{Tool, ToolContext, ToolOutput, arg_str, path_subject};

/// Providers accept about 5 MB of base64, so 3.5 MB of picture.
pub(crate) const MAX_BYTES: u64 = 3_500_000;

/// The media type of a picture, from its first bytes (the file name may lie).
pub(crate) fn sniff(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

/// `image_view`: sends a PNG, JPEG, GIF or WebP file to the model.
pub struct View;

impl Tool for View {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "image_view".into(),
            description: "Look at a picture in the workspace (PNG, JPEG, GIF or WebP, up to 3.5 MB): \
                screenshots, photos, charts, scanned or rendered PDF pages. The picture is sent to you \
                after the tool results. Needs a model that accepts images. Resize larger pictures first \
                (see the read-image skill)."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Picture path, relative to the workspace root" }
                },
                "required": ["path"]
            }),
        }
    }
    fn capability(&self) -> Capability {
        Capability::Read
    }
    fn subject(&self, args: &Value, ctx: &ToolContext) -> Subject {
        path_subject(args, ctx, "path")
    }
    fn execute<'a>(&'a self, args: Value, ctx: &'a ToolContext) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async move {
            let raw = match arg_str(&args, "path") {
                Ok(p) => p,
                Err(o) => return o,
            };
            let path = match ctx.resolve(raw) {
                Ok(p) => p,
                Err(e) => return ToolOutput::err(e),
            };
            let size = match std::fs::metadata(&path) {
                Ok(m) if m.is_dir() => return ToolOutput::err("that is a directory"),
                Ok(m) => m.len(),
                Err(e) => return ToolOutput::err(format!("cannot read: {e}")),
            };
            if size > MAX_BYTES {
                return ToolOutput::err(format!(
                    "picture is {:.1} MB; the limit is 3.5 MB. Resize it first (read-image skill: \
                     image_info.py --resize-max 1568 --out .nasaq/local/renders/…)",
                    size as f64 / 1_000_000.0
                ));
            }
            let bytes = match std::fs::read(&path) {
                Ok(b) => b,
                Err(e) => return ToolOutput::err(format!("cannot read: {e}")),
            };
            let Some(media_type) = sniff(&bytes) else {
                return ToolOutput::err(
                    "not a PNG, JPEG, GIF or WebP picture. SVG is text: read it with fs_read. \
                     Convert other formats first (read-image skill).",
                );
            };
            let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
            let mut out = ToolOutput::ok(format!(
                "Attached {} ({media_type}, {} KB); it follows the tool results.",
                ctx.display(&path),
                bytes.len().div_ceil(1024)
            ));
            out.images.push(Part::Image { media_type: media_type.into(), data });
            out
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG_1X1: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00,
        0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00,
        0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D,
        0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn sniffs_by_content() {
        assert_eq!(sniff(PNG_1X1), Some("image/png"));
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(sniff(b"<svg xmlns"), None);
    }

    #[tokio::test]
    async fn attaches_a_picture_and_refuses_others() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("dot.txt"), PNG_1X1).expect("write");
        std::fs::write(dir.path().join("a.svg"), "<svg/>").expect("write");
        let ctx = ToolContext::new(dir.path()).expect("ctx");

        let out = View.execute(json!({ "path": "dot.txt" }), &ctx).await;
        assert!(!out.is_error, "{}", out.content);
        match out.images.as_slice() {
            [Part::Image { media_type, data }] => {
                assert_eq!(media_type, "image/png", "sniffed, not taken from the name");
                assert!(!data.is_empty());
            }
            other => panic!("expected one image, got {other:?}"),
        }

        let svg = View.execute(json!({ "path": "a.svg" }), &ctx).await;
        assert!(svg.is_error && svg.images.is_empty());
        let outside = View.execute(json!({ "path": "../x.png" }), &ctx).await;
        assert!(outside.is_error);
    }
}
