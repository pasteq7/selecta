//! Image-only, content-addressed access to this profile's derived artwork.
use crate::library::{self, artwork};
use tauri::http::{Request, Response};

pub fn parse(request: &Request<Vec<u8>>) -> Option<(&str, u32)> {
    if request.method() != "GET" || request.uri().query().is_some() || !request.body().is_empty() {
        return None;
    }
    let mut parts = request.uri().path().strip_prefix("/v1/")?.split('/');
    let key = parts.next()?;
    let size_text = parts.next()?;
    let size = size_text.parse::<u32>().ok()?;
    (parts.next().is_none()
        && artwork::valid_key(key)
        && artwork::SIZES.contains(&size)
        && size.to_string() == size_text)
        .then_some((key, size))
}
pub fn response(
    lib: &library::Library,
    request: Request<Vec<u8>>,
    origin: &str,
) -> Response<Vec<u8>> {
    let Some((key, size)) = parse(&request) else {
        return failure(400);
    };
    for header in ["origin", "referer"] {
        if let Some(value) = request.headers().get(header) {
            if !value
                .to_str()
                .ok()
                .and_then(|s| tauri::Url::parse(s).ok())
                .is_some_and(|url| crate::trusted_origin(&url, cfg!(debug_assertions)))
            {
                return failure(403);
            }
        }
    }
    match artwork::variant(&lib.art_dir, key, size) {
        Ok(Some(bytes)) => {
            lib.queue_artwork_upgrade(key);
            Response::builder()
                .header("Content-Type", "image/jpeg")
                .header("Cache-Control", "private, max-age=31536000, immutable")
                .header("Access-Control-Allow-Origin", origin)
                .header("Vary", "Origin")
                .header("X-Content-Type-Options", "nosniff")
                .body(bytes)
                .expect("Fixed image response headers")
        }
        Ok(None) => failure(404),
        Err(_) => failure(422),
    }
}
pub fn failure(status: u16) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .body(Vec::new())
        .expect("Fixed error response")
}
