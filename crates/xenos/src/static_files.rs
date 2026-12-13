use bytes::Bytes;
use http_body_util::Full;
use hyper::Response;
use hyper::header::{CONTENT_TYPE, HeaderValue};
use std::collections::HashMap;
use std::fs::read;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, RwLock};

struct CachedFile {
    body: Bytes,
    content_type: HeaderValue,
}

impl CachedFile {
    fn to_response(&self) -> Response<Full<Bytes>> {
        let mut response = Response::new(Full::new(
            self.body
                .clone(),
        ));
        response
            .headers_mut()
            .insert(
                CONTENT_TYPE,
                self.content_type
                    .clone(),
            );
        response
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

    /// Return the path relative to this mount, or `None` if `path` is outside
    /// the mount. Matching happens on path-segment boundaries, so `/static`
    /// matches `/static` and `/static/...`, but not `/staticfile`.
    fn relative_path<'a>(&self, path: &'a str) -> Option<&'a str> {
        let rest = if self
            .prefix
            .is_empty()
        {
            path
        } else {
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
            // Another worker may have populated the same entry while this one
            // was reading the file; keep whichever landed first.
            cache
                .entry(relative)
                .or_insert(file);
        }
    }
}

/// Serve a directory from the filesystem.
/// ## Params
/// - `mounts` name of the directory
/// - `path` Its location
/// ## Returns
/// - An option containing the contents of the static directory
pub(crate) async fn serve_static(mounts: &[StaticMount], path: &str) -> Option<Response<Full<Bytes>>> {
    let (mount, relative) = mounts
        .iter()
        .find_map(|mount| {
            mount
                .relative_path(path)
                .map(|relative| (mount, relative))
        })?;

    // An empty relative path means "directory index".
    let relative = if relative.is_empty() { "index.html" } else { relative };

    if let Some(cached) = mount.cached(relative) {
        return Some(cached.to_response());
    }

    let safe_file = resolve_path(&mount.root, relative)?;
    let bytes = read(&safe_file).ok()?;
    let mime = mime_guess::from_path(&safe_file)
        .first_raw()
        .unwrap_or("application/octet-stream");

    let cached = Arc::new(CachedFile {
        body: Bytes::from(bytes),
        content_type: HeaderValue::from_static(mime),
    });

    mount.store(relative.to_owned(), Arc::clone(&cached));
    Some(cached.to_response())
}

/// ## Params
/// - `root` directory
/// - `rel` target file
/// ## Returns
/// - An option containing the owned mutable path
fn resolve_path(root: &Path, rel: &str) -> Option<PathBuf> {
    let mut full_path = root.to_path_buf();

    // if there is no file matching what the user passes in, return `index.html`
    // otherwise, return the passed in file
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
    use super::*;
    use http_body_util::BodyExt;
    use std::fs::{create_dir_all, remove_dir_all, remove_file, write};
    //use allspark;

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

        assert_eq!(resolve_path(root, "app.js"), Some(PathBuf::from("/srv/www/app.js")));
        assert_eq!(resolve_path(root, "../secret"), None);
        assert_eq!(resolve_path(root, "/etc/passwd"), None);
    }

    #[allspark::test]
    fn caches_served_files() {
        allspark::block_on(async {
            let dir = std::env::temp_dir().join(format!(
                "xenos-static-test-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            create_dir_all(&dir).expect("create temp dir");
            write(dir.join("hello.txt"), b"hello").expect("write fixture");

            let mounts = vec![StaticMount::new("/static".to_owned(), dir.clone())];

            let response = serve_static(&mounts, "/static/hello.txt")
                .await
                .expect("first request serves file");
            let body = response
                .into_body()
                .collect()
                .await
                .expect("read body")
                .to_bytes();
            assert_eq!(body.as_ref(), b"hello");

            // Cached files should continue to be served after the source is gone.
            remove_file(dir.join("hello.txt")).expect("remove fixture");
            assert!(
                serve_static(&mounts, "/static/hello.txt")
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
    fn resolve_path_accepts_curdir_and_nested_files() {
        let root = Path::new("/srv/www");

        assert_eq!(
            resolve_path(root, "./nested/app.js"),
            Some(PathBuf::from("/srv/www/nested/app.js"))
        );
        assert_eq!(resolve_path(root, ""), Some(PathBuf::from("/srv/www/index.html")));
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
            let response = serve_static(&mounts, path)
                .await
                .expect("directory index is served");
            assert_eq!(
                response
                    .headers()
                    .get(CONTENT_TYPE)
                    .and_then(|value| value
                        .to_str()
                        .ok()),
                Some("text/html")
            );
            assert_eq!(response_body(response).await, b"<h1>home</h1>");
        }

        let response = serve_static(&mounts, "/static/app.css")
            .await
            .expect("css is served");
        assert_eq!(
            response
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|value| value
                    .to_str()
                    .ok()),
            Some("text/css")
        );

        let response = serve_static(&mounts, "/static/nested/note.txt")
            .await
            .expect("nested file is served");
        assert_eq!(response_body(response).await, b"note");

        let response = serve_static(&mounts, "/static/data.unknown-ext")
            .await
            .expect("unknown extension still serves");
        assert_eq!(
            response
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|value| value
                    .to_str()
                    .ok()),
            Some("application/octet-stream")
        );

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
        write(parent.join("oxide-static-secret.txt"), b"secret").expect("write secret");

        let mounts = vec![StaticMount::new("/static".to_owned(), dir.clone())];

        assert!(
            serve_static(&mounts, "/static/missing.txt")
                .await
                .is_none(),
            "missing files are not served"
        );
        assert!(
            serve_static(&mounts, "/static/../oxide-static-secret.txt")
                .await
                .is_none(),
            "parent-directory traversal is rejected"
        );
        assert!(
            serve_static(&mounts, "/static/%2e%2e/oxide-static-secret.txt")
                .await
                .is_none(),
            "encoded traversal does not resolve to a cached file"
        );

        remove_file(parent.join("oxide-static-secret.txt")).ok();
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

        let response = serve_static(&mounts, "/static/app.txt")
            .await
            .expect("first mount serves the file");
        assert_eq!(response_body(response).await, b"first");

        remove_dir_all(&first).ok();
        remove_dir_all(&second).ok();
    }

    fn test_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "oxide-static-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ))
    }

    async fn response_body(response: Response<Full<Bytes>>) -> Vec<u8> {
        response
            .into_body()
            .collect()
            .await
            .expect("read response body")
            .to_bytes()
            .to_vec()
    }
}
