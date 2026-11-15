use crate::types::{OxideRequest, ServerState};
use bytes::Bytes;
use http_body_util::BodyExt;
use http_body_util::Full;
use hyper::header::{HeaderName, HeaderValue};
use hyper::{Request, Response, StatusCode};
use napi::bindgen_prelude::Buffer;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;
use tokio::fs;
use tokio::sync::RwLock;

pub fn text_response(status: StatusCode, msg: &str) -> Response<Full<Bytes>> {
    Response::builder()
        .status(status)
        .header("Content-Type", "text/plain; charset=utf-8")
        .body(Full::new(Bytes::from(msg.to_string())))
        .unwrap()
}

pub fn resolve_safe_path(root: &Path, rel: &str) -> Option<PathBuf> {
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

pub async fn handle_http_request(
    req: Request<hyper::body::Incoming>, state: Arc<RwLock<ServerState>>,
) -> anyhow::Result<Response<Full<Bytes>>, hyper::Error> {
    let method = req.method().to_string();
    let path = req.uri().path().to_string();

    // 1. Check dynamic radix-tree routes first
    let matched_route = {
        let guard = state.read().await;
        guard.routers.get(&method).and_then(|router| {
            router.at(&path).ok().map(|m| {
                let params: HashMap<String, String> = m.params.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
                (Arc::clone(m.value), params)
            })
        })
    };

    if let Some((ts_callback, params)) = matched_route {
        // Parse query string (?a=1&b=two) natively in Rust
        let query: HashMap<String, String> = req
            .uri()
            .query()
            .map(|q| form_urlencoded::parse(q.as_bytes()).into_owned().collect())
            .unwrap_or_default();

        // Extract incoming HTTP headers into a lowercase HashMap
        let mut headers = HashMap::with_capacity(req.headers().len());
        for (name, value) in req.headers() {
            if let Ok(val_str) = value.to_str() {
                headers.insert(name.as_str().to_lowercase(), val_str.to_string());
            }
        }

        let body_bytes = match req.collect().await {
            Ok(collected) => collected.to_bytes().to_vec(),
            Err(_) => Vec::new(),
        };

        let native_req = OxideRequest {
            method,
            path,
            params,
            query,
            headers,
            body: Buffer::from(body_bytes),
        };

        return match ts_callback.call_async(native_req).await {
            Ok(promise) => match promise.await {
                Ok(native_res) => {
                    let content_type = native_res.content_type.unwrap_or_else(|| "text/plain; charset=utf-8".to_string());

                    let mut builder = Response::builder().status(native_res.status).header("Content-Type", content_type);

                    // Attach any custom response headers returned by TypeScript
                    if let Some(res_headers) = native_res.headers {
                        for (k, v) in res_headers {
                            if let (Ok(h_name), Ok(h_val)) = (HeaderName::from_str(&k), HeaderValue::from_str(&v)) {
                                builder = builder.header(h_name, h_val);
                            }
                        }
                    }

                    Ok(builder.body(Full::new(Bytes::from(native_res.body.to_vec()))).unwrap())
                }
                Err(err) => Ok(text_response(StatusCode::INTERNAL_SERVER_ERROR, &err.to_string())),
            },
            Err(err) => Ok(text_response(StatusCode::INTERNAL_SERVER_ERROR, &err.to_string())),
        };
    }

    // Static file serving in pure Rust
    if method == "GET" || method == "HEAD" {
        let static_target = {
            let guard = state.read().await;
            guard.static_mounts.iter().find_map(|(prefix, root_dir)| {
                if path == *prefix || path.starts_with(&format!("{}/", prefix)) || prefix.is_empty() {
                    let rel = path.strip_prefix(prefix).unwrap_or(&path).trim_start_matches('/');
                    Some((root_dir.clone(), rel.to_string()))
                } else {
                    None
                }
            })
        };

        if let Some((root_dir, rel_path)) = static_target {
            if let Some(safe_file) = resolve_safe_path(&root_dir, &rel_path) {
                if let Ok(bytes) = fs::read(&safe_file).await {
                    let mime = mime_guess::from_path(&safe_file).first_or_octet_stream().to_string();

                    return Ok(Response::builder()
                        .status(StatusCode::OK)
                        .header("Content-Type", mime)
                        .body(Full::new(Bytes::from(bytes)))
                        .unwrap());
                }
            }
        }
    }

    Ok(text_response(StatusCode::NOT_FOUND, "404 Not Found"))
}
