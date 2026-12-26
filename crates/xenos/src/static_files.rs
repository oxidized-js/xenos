use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs::{read, read_dir};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, RwLock};

use crate::conn::Response;
use bytes::Bytes;
use http::HeaderValue;

struct CachedFile {
    body: Bytes,
    content_type: HeaderValue,
}

impl CachedFile {
    fn to_response(&self) -> Response {
        Response {
            status: Some(200),
            body: self
                .body
                .clone(),
            content_type: Some(
                self.content_type
                    .clone(),
            ),
            headers: None,
            cookies: None,
        }
    }
}

/// A directory mounted at a URL prefix.
///
/// Files are cached in memory the first time they are requested. Changes made
/// to the filesystem after a file has been cached are not picked up until the
/// server is restarted.
pub(crate) struct StaticMount {
    prefix: String,
    root: PathBuf,
    cache: RwLock<HashMap<String, Arc<CachedFile>>>,
}

impl StaticMount {
    pub(crate) fn new(prefix: String, root: PathBuf) -> Self {
        Self {
            prefix,
            root,
            cache: RwLock::new(HashMap::new()),
        }
    }

    fn relative_path<'a>(&self, path: &'a str) -> Option<&'a str> {
        let rest = if self
            .prefix
            .is_empty()
        {
            path
        }
        else {
            let rest = path.strip_prefix(
                self.prefix
                    .as_str(),
            )?;

            if !rest.is_empty() && !rest.starts_with('/') {
                return None;
            }
            rest
        };

        Some(rest.trim_start_matches('/'))
    }

    fn cached(&self, relative: &str) -> Option<Arc<CachedFile>> {
        self.cache
            .read()
            .ok()?
            .get(relative)
            .cloned()
    }

    fn store(&self, relative: String, file: Arc<CachedFile>) {
        if let Ok(mut cache) = self
            .cache
            .write()
        {
            cache
                .entry(relative)
                .or_insert(file);
        }
    }
}

pub(crate) async fn try_serve_static(mounts: &[StaticMount], path: &str) -> Option<Response> {
    let (mount, relative) = mounts
        .iter()
        .find_map(|mount| {
            mount
                .relative_path(path)
                .map(|relative| (mount, relative))
        })?;

    let requested_path = if relative.is_empty() {
        mount
            .root
            .clone()
    }
    else {
        resolve_path(&mount.root, relative)?
    };

    let (safe_file, cache_key) = if requested_path.is_dir() {
        let index_file = requested_path.join("index.html");
        let index_key = if relative.is_empty() {
            "index.html".to_owned()
        }
        else {
            format!("{}/index.html", relative.trim_end_matches('/'))
        };

        if index_file.is_file()
            || mount
                .cached(&index_key)
                .is_some()
        {
            (index_file, index_key)
        }
        else {
            return directory_listing(&requested_path, path);
        }
    }
    else {
        (requested_path, relative.to_owned())
    };

    if let Some(cached) = mount.cached(&cache_key) {
        return Some(cached.to_response());
    }

    let bytes = read(&safe_file).ok()?;

    let mime = mime_guess::from_path(&safe_file)
        .first_raw()
        .unwrap_or("application/octet-stream");

    let cached = Arc::new(CachedFile {
        body: Bytes::from(bytes),
        content_type: HeaderValue::from_static(mime),
    });

    mount.store(cache_key, Arc::clone(&cached));

    Some(cached.to_response())
}

fn directory_listing(directory: &Path, request_path: &str) -> Option<Response> {
    let mut entries = Vec::new();
    for entry in read_dir(directory).ok()? {
        let entry = entry.ok()?;
        let Some(name) = entry
            .file_name()
            .to_str()
            .map(str::to_owned)
        else {
            continue;
        };
        entries.push((
            name,
            entry
                .file_type()
                .ok()?
                .is_dir(),
        ));
    }
    entries.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
    });

    let base_path = format!("{}/", request_path.trim_end_matches('/'));
    let mut html = String::from(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Directory listing</title></head><body><h1>Directory listing</h1><ul>",
    );
    for (name, is_directory) in entries {
        let mut href = base_path.clone();
        href.push_str(&encode_path_segment(&name));
        if is_directory {
            href.push('/');
        }

        let _ = write!(
            html,
            "<li><a href=\"{}\">{}{}</a></li>",
            escape_html(&href),
            escape_html(&name),
            if is_directory { "/" } else { "" }
        );
    }
    html.push_str("</ul></body></html>");

    Some(Response::html(Bytes::from(html)))
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn encode_path_segment(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(byte as char);
        }
        else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

fn resolve_path(root: &Path, rel: &str) -> Option<PathBuf> {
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

#[cfg(test)]
mod tests {
    use std::fs::{create_dir_all, remove_dir_all, remove_file, write};
    use super::*;

    #[allspark::test]
    fn relative_path_matches_on_segment_boundaries() {
        let mount = StaticMount::new("/static".to_owned(), PathBuf::from("."));

        assert_eq!(mount.relative_path("/static"), Some(""));

        assert_eq!(mount.relative_path("/static/app.js"), Some("app.js"));

        assert_eq!(mount.relative_path("/staticfile"), None);

        assert_eq!(mount.relative_path("/other/app.js"), None);
    }

    #[allspark::test]
    fn root_mount_matches_everything() {
        let mount = StaticMount::new(String::new(), PathBuf::from("."));

        assert_eq!(mount.relative_path("/"), Some(""));

        assert_eq!(mount.relative_path("/app.js"), Some("app.js"));

        assert_eq!(mount.relative_path("/nested/app.js"), Some("nested/app.js"));
    }

    #[allspark::test]
    fn resolve_path_rejects_traversal() {
        let root = Path::new("/srv/www");

        assert_eq!(
            resolve_path(root, "app.js"),
            Some(PathBuf::from("/srv/www/app.js"))
        );

        assert_eq!(resolve_path(root, "../secret"), None);

        assert_eq!(resolve_path(root, "/etc/passwd"), None);
    }

    #[allspark::test]
    fn caches_served_files() {
        allspark::block_on(async {
            let dir = test_dir("cache");

            create_dir_all(&dir).expect("create temp dir");

            write(dir.join("hello.txt"), b"hello").expect("write fixture");

            let mounts = vec![StaticMount::new("/static".to_owned(), dir.clone())];

            let response = try_serve_static(&mounts, "/static/hello.txt")
                .await
                .expect("first request serves file");

            assert_eq!(
                response
                    .body
                    .as_ref(),
                b"hello"
            );

            remove_file(dir.join("hello.txt")).expect("remove fixture");

            assert!(
                try_serve_static(&mounts, "/static/hello.txt")
                    .await
                    .is_some(),
                "cached file should still be served"
            );

            remove_dir_all(&dir).ok();
        })
    }

    #[allspark::test]
    fn relative_path_handles_trailing_slashes_and_nested_prefixes() {
        let mount = StaticMount::new("/assets/static".to_owned(), PathBuf::from("."));

        assert_eq!(mount.relative_path("/assets/static"), Some(""));

        assert_eq!(mount.relative_path("/assets/static/"), Some(""));

        assert_eq!(mount.relative_path("/assets/static/app.js"), Some("app.js"));

        assert_eq!(mount.relative_path("/assets/static-file"), None);

        assert_eq!(mount.relative_path("/assets"), None);
    }

    #[allspark::test]
    fn resolve_path_accepts_current_dir_and_nested_files() {
        let root = Path::new("/srv/www");

        assert_eq!(
            resolve_path(root, "./nested/app.js"),
            Some(PathBuf::from("/srv/www/nested/app.js"))
        );

        assert_eq!(
            resolve_path(root, ""),
            Some(PathBuf::from("/srv/www/index.html"))
        );
    }

    #[allspark::test]
    async fn serves_directory_index_and_detects_mime_types() {
        let dir = test_dir("index-and-mime");

        create_dir_all(dir.join("nested")).expect("create fixture dirs");

        write(dir.join("index.html"), b"<h1>home</h1>").expect("write index");

        write(dir.join("app.css"), b"body { color: red }").expect("write css");

        write(dir.join("nested/note.txt"), b"note").expect("write text");

        write(dir.join("data.unknown-ext"), b"binary").expect("write binary");

        let mounts = vec![StaticMount::new("/static".to_owned(), dir.clone())];

        for path in ["/static", "/static/"] {
            let response = try_serve_static(&mounts, path)
                .await
                .expect("directory index is served");

            assert_eq!(
                response
                    .content_type
                    .as_ref()
                    .and_then(|v| v
                        .to_str()
                        .ok()),
                Some("text/html")
            );

            assert_eq!(
                response
                    .body
                    .as_ref(),
                b"<h1>home</h1>"
            );
        }

        let response = try_serve_static(&mounts, "/static/app.css")
            .await
            .expect("css is served");

        assert_eq!(
            response
                .content_type
                .as_ref()
                .and_then(|v| v
                    .to_str()
                    .ok()),
            Some("text/css")
        );

        let response = try_serve_static(&mounts, "/static/nested/note.txt")
            .await
            .expect("nested file is served");

        assert_eq!(
            response
                .body
                .as_ref(),
            b"note"
        );

        let response = try_serve_static(&mounts, "/static/data.unknown-ext")
            .await
            .expect("unknown extension still serves");

        assert_eq!(
            response
                .content_type
                .as_ref()
                .and_then(|v| v
                    .to_str()
                    .ok()),
            Some("application/octet-stream")
        );

        remove_dir_all(&dir).ok();
    }

    #[allspark::test]
    async fn lists_directory_contents_when_index_is_missing() {
        let dir = test_dir("directory-listing");

        create_dir_all(dir.join("<folder>")).expect("create fixture directory");
        write(dir.join("a&b.txt"), b"file").expect("write fixture file");

        let mounts = vec![StaticMount::new("/static".to_owned(), dir.clone())];
        let response = try_serve_static(&mounts, "/static/")
            .await
            .expect("directory listing is served");
        let body = std::str::from_utf8(&response.body).expect("listing is valid UTF-8");

        assert_eq!(
            response
                .content_type
                .as_ref()
                .and_then(|value| value
                    .to_str()
                    .ok()),
            Some("text/html; charset=utf-8")
        );
        assert!(body.contains("href=\"/static/a%26b.txt\">a&amp;b.txt</a>"));
        assert!(body.contains("href=\"/static/%3Cfolder%3E/\">&lt;folder&gt;/</a>"));

        remove_dir_all(&dir).ok();
    }

    #[allspark::test]
    async fn missing_files_and_traversal_attempts_return_none() {
        let dir = test_dir("traversal");

        let parent = dir
            .parent()
            .expect("temp dir has a parent")
            .to_path_buf();

        create_dir_all(&dir).expect("create fixture dir");

        write(parent.join("xenos-static-secret.txt"), b"secret").expect("write secret");

        let mounts = vec![StaticMount::new("/static".to_owned(), dir.clone())];

        assert!(
            try_serve_static(&mounts, "/static/missing.txt")
                .await
                .is_none()
        );

        assert!(
            try_serve_static(&mounts, "/static/../xenos-static-secret.txt")
                .await
                .is_none()
        );

        assert!(
            try_serve_static(&mounts, "/static/%2e%2e/xenos-static-secret.txt")
                .await
                .is_none()
        );

        remove_file(parent.join("xenos-static-secret.txt")).ok();

        remove_dir_all(&dir).ok();
    }

    #[allspark::test]
    async fn first_matching_mount_wins() {
        let first = test_dir("first-mount");

        let second = test_dir("second-mount");

        create_dir_all(&first).expect("create first dir");

        create_dir_all(&second).expect("create second dir");

        write(first.join("app.txt"), b"first").expect("write first file");

        write(second.join("app.txt"), b"second").expect("write second file");

        let mounts = vec![
            StaticMount::new("/static".to_owned(), first.clone()),
            StaticMount::new("/static".to_owned(), second.clone()),
        ];

        let response = try_serve_static(&mounts, "/static/app.txt")
            .await
            .expect("first mount serves the file");

        assert_eq!(
            response
                .body
                .as_ref(),
            b"first"
        );

        remove_dir_all(&first).ok();
        remove_dir_all(&second).ok();
    }

    fn test_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "xenos-static-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ))
    }
}
