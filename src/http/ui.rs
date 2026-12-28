//! The web app's files, built into the binary.

use std::collections::HashMap;
use std::io::Write;
use std::sync::OnceLock;

use flate2::Compression;
use flate2::write::GzEncoder;
use kinetio_http::{Request, Response, StatusCode};
use rust_embed::Embed;

use crate::usecase::hex;

#[derive(Embed)]
#[folder = "web/dist"]
struct Dist;

const POLICY: &str = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
    worker-src 'self' blob:; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

struct File {
    kind: &'static str,
    etag: String,
    plain: &'static [u8],
    /// Only when it is smaller.
    gzip: Option<&'static [u8]>,
}

/// Every file, compressed once. They live as long as the process, so
/// leaking them lets each answer borrow them.
fn files() -> &'static HashMap<String, File> {
    static FILES: OnceLock<HashMap<String, File>> = OnceLock::new();
    FILES.get_or_init(|| {
        Dist::iter()
            .filter_map(|name| {
                let file = Dist::get(&name)?;
                let etag = format!("\"{}\"", hex(&file.metadata.sha256_hash()[..12]));
                let plain: &'static [u8] = Box::leak(file.data.into_owned().into_boxed_slice());
                let mut gz = GzEncoder::new(Vec::new(), Compression::best());
                gz.write_all(plain).ok()?;
                let gz = gz.finish().ok()?;
                let file = File {
                    kind: kind(&name),
                    etag,
                    gzip: (gz.len() < plain.len()).then(|| &*Box::leak(gz.into_boxed_slice())),
                    plain,
                };
                Some((name.into_owned(), file))
            })
            .collect()
    })
}

fn kind(name: &str) -> &'static str {
    match name.rsplit_once('.').map_or("", |(_, ext)| ext) {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn accepts_gzip(req: &Request<'_>) -> bool {
    let accept = req.header("accept-encoding").unwrap_or_default();
    accept.split(',').any(|e| {
        let (name, q) = e.split_once(';').unwrap_or((e, ""));
        name.trim() == "gzip" && !matches!(q.trim(), "q=0" | "q=0.0")
    })
}

/// The app's page, for every address the app itself routes.
pub fn app(req: &Request<'_>) -> Response {
    match files().get("index.html") {
        Some(f) => serve(req, f, "no-cache")
            .header("content-security-policy", POLICY)
            .header("referrer-policy", "same-origin")
            .header("cross-origin-opener-policy", "same-origin")
            .header(
                "permissions-policy",
                "camera=(), geolocation=(), microphone=()",
            ),
        None => Response::new(StatusCode::NOT_FOUND).body(
            "The web app is not in this build. Run `bun run build` in web/, then build again.\n",
        ),
    }
}

/// A file of the app. The service worker asks for the page by its name.
#[must_use]
pub fn file(req: &Request<'_>, name: &str) -> Option<Response> {
    if name == "index.html" {
        return Some(app(req));
    }
    let f = files().get(name)?;
    // Vite puts a hash of the content in the names under assets/.
    let cache = if name.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    Some(serve(req, f, cache))
}

fn serve(req: &Request<'_>, f: &File, cache: &'static str) -> Response {
    let known = req.header("if-none-match").is_some_and(|tags| {
        tags.split(',')
            .any(|t| t.trim().trim_start_matches("W/") == f.etag)
    });
    let status = if known {
        StatusCode::NOT_MODIFIED
    } else {
        StatusCode::OK
    };
    let r = Response::new(status)
        .header("etag", f.etag.clone())
        .header("cache-control", cache)
        .header("vary", "accept-encoding");
    if known {
        return r;
    }
    let r = r.header("content-type", f.kind);
    match f.gzip.filter(|_| accepts_gzip(req)) {
        Some(gz) => r.header("content-encoding", "gzip").body(gz),
        None => r.body(f.plain),
    }
}
