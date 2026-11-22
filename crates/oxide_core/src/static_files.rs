use std::path::{Component, Path, PathBuf};

use bytes::Bytes;
use http_body_util::Full;
use hyper::header::CONTENT_TYPE;
use hyper::{Response, StatusCode};
use tokio::fs;

pub(crate) async fn try_serve_static(mounts: &[(String, PathBuf)], path: &str) -> Option<Response<Full<Bytes>>> {
    let (root_dir, rel_path) = mounts.iter().find_map(|(prefix, root_dir)| {
        if path == *prefix || path.starts_with(&format!("{}/", prefix)) || prefix.is_empty() {
            let rel = path.strip_prefix(prefix).unwrap_or(path).trim_start_matches('/');
            Some((root_dir.clone(), rel.to_string()))
        } else {
            None
        }
    })?;

    let safe_file = resolve_safe_path(&root_dir, &rel_path)?;
    let bytes = fs::read(&safe_file).await.ok()?;
    let mime = mime_guess::from_path(&safe_file).first_or_octet_stream().to_string();

    Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, mime)
        .body(Full::new(Bytes::from(bytes)))
        .ok()
}

fn resolve_safe_path(root: &Path, rel: &str) -> Option<PathBuf> {
    let mut full_path = root.to_path_buf();
    let target = if rel.is_empty() { "index.html" } else { rel };

    for component in Path::new(target).components() {
        match component {
            Component::Normal(part) => full_path.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }

    Some(full_path)
}
