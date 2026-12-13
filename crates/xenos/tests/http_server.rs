mod support;

use std::path::PathBuf;
use std::{future::Future, pin::Pin};

use bytes::Bytes;
use hyper::header::HeaderValue;
use serde::{Deserialize, Serialize};
use support::{request, start};
use xenos::{
    FromXRequest,
	Json,
	JsonBody,
	ParamValue,
	Params,
	PathParam,
	QueryParams,
	XRequest,
	XResponse,
	XenosError,
	XenosServer,
	delete,
	get,
	patch,
	post,
	put,
};

fn json_response<T: Serialize>(value: &T) -> XResponse {
    XResponse::json(serde_json::to_vec(value).expect("test value serializes"))
}

fn temp_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("xenos-http-test-{name}-{}", std::process::id()))
}

struct RequestDetails {
    method: String,
    role: Option<String>,
    token: Option<String>,
}

impl FromXRequest for RequestDetails {
    type Future<'a> = std::future::Ready<Result<Self, XResponse>>;

    fn from_x_request(req: &mut XRequest, _: usize) -> Self::Future<'_> {
        std::future::ready(Ok(Self {
            method: req.method().to_owned(),
            role: req.query_param("role").map(|value| value.into_owned()),
            token: req.header("x-token").map(str::to_owned),
        }))
    }
}

struct TextBody(String);

impl FromXRequest for TextBody {
    type Future<'a> = Pin<Box<dyn Future<Output = Result<Self, XResponse>> + Send + 'a>>;

    fn from_x_request(req: &mut XRequest, _: usize) -> Self::Future<'_> {
        Box::pin(async move { req.text().await.map(Self) })
    }
}

struct BytesBody(Bytes);

impl FromXRequest for BytesBody {
    type Future<'a> = Pin<Box<dyn Future<Output = Result<Self, XResponse>> + Send + 'a>>;

    fn from_x_request(req: &mut XRequest, _: usize) -> Self::Future<'_> {
        Box::pin(async move { req.bytes().await.map(Self) })
    }
}

struct ConsumedBody;

impl FromXRequest for ConsumedBody {
    type Future<'a> = Pin<Box<dyn Future<Output = Result<Self, XResponse>> + Send + 'a>>;

    fn from_x_request(req: &mut XRequest, _: usize) -> Self::Future<'_> {
        Box::pin(async move {
            req.bytes().await?;
            req.bytes().await?;
            Ok(Self)
        })
    }
}

#[get("/tests/methods/users/{id}/posts/{post}")]
async fn method_get(
    PathParam(id): PathParam<String>,
    PathParam(post): PathParam<String>,
    RequestDetails { role, token, .. }: RequestDetails,
) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "id": id,
        "post": post,
        "role": role.as_deref().unwrap_or("member"),
        "token": token,
    }))
}

#[post("/tests/methods/echo")]
async fn method_post(TextBody(body): TextBody) -> XResponse {
    XResponse::text(format!("echo:{body}")).status(201)
}

#[put("/tests/methods/methods")]
async fn method_put(RequestDetails { method, .. }: RequestDetails) -> String {
    method
}

#[patch("/tests/methods/methods")]
async fn method_patch(RequestDetails { method, .. }: RequestDetails) -> String {
    method
}

#[delete("/tests/methods/methods")]
async fn method_delete(RequestDetails { method, .. }: RequestDetails) -> String {
    method
}

#[get("/tests/metadata/value")]
async fn metadata_response() -> XResponse {
    XResponse {
        status: Some(201),
        body: Bytes::from_static(b"created"),
        content_type: Some(HeaderValue::from_static("application/json")),
        headers: Some(vec![
            ("x-custom".to_string(), "yes".to_string()),
            ("bad header".to_string(), "ignored".to_string()),
        ]),
        cookies: Some(vec!["a=1; Path=/".to_string(), "b=2; HttpOnly".to_string()]),
    }
}

#[get("/tests/metadata/empty")]
async fn empty_response() -> XResponse {
    XResponse::default()
}

#[post("/tests/body/limit")]
async fn body_limit(BytesBody(body): BytesBody) -> XResponse {
    XResponse::text(body)
}

#[post("/tests/body/twice")]
async fn body_twice(_: ConsumedBody) -> XResponse {
    XResponse::text("unexpected")
}

#[get("/tests/routes/catchall/files/{*path}")]
async fn catch_all(PathParam(path): PathParam<String>) -> String {
    path
}

#[get("/tests/routes/literal/{{id}}")]
async fn literal_braces() -> String {
    "none".to_string()
}

#[post("/tests/body/utf8")]
async fn invalid_utf8(TextBody(body): TextBody) -> String {
    body
}

#[post("/tests/extractors/json")]
async fn json_body(JsonBody(payload): JsonBody<Payload>) -> Json<Payload> {
    Json(payload)
}

#[get("/tests/extractors/search")]
async fn query_params(QueryParams(search): QueryParams<Search>) -> Json<Search> {
    Json(search)
}

#[get("/tests/extractors/number/{id}")]
async fn path_param(PathParam(id): PathParam<u64>) -> String {
    id.to_string()
}

#[get("/tests/static-precedence/files/{name}")]
async fn dynamic_file(PathParam(name): PathParam<String>) -> String {
    name
}

#[allspark::test]
async fn routes_by_method_with_params_query_and_headers() {
    let server = XenosServer::new();
    let port = start(&server).await;

    let response = request(
        port,
        "GET",
        "/tests/methods/users/42/posts/7?role=admin+user&ignored=1",
        &[("x-token", "secret")],
        b"",
    );
    assert_eq!(response.status, 200);
    assert_eq!(
        response
            .header("content-type")
            .expect("JSON content type"),
        "application/json"
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&response.body).expect("valid JSON"),
        serde_json::json!({
            "id": "42",
            "post": "7",
            "role": "admin user",
            "token": "secret",
        })
    );

    let response = request(port, "POST", "/tests/methods/echo", &[], b"hello");
    assert_eq!(response.status, 201);
    assert_eq!(response.text(), "echo:hello");

    for method in ["PUT", "PATCH", "DELETE"] {
        let response = request(port, method, "/tests/methods/methods", &[], b"");
        assert_eq!(response.status, 200);
        assert_eq!(response.text(), method);
    }

    assert_eq!(request(port, "GET", "/tests/methods/methods", &[], b"").status, 404);
    assert_eq!(request(port, "POST", "/tests/methods/users/42/posts/7", &[], b"").status, 404);
    assert_eq!(
        request(port, "GET", "/tests/methods/users/42/posts/7?role=x", &[], b"").status,
        200
    );
}

#[allspark::test]
async fn static_text_json_and_response_metadata() {
    let server = XenosServer::new();

    server
        .static_text("/static-text", Bytes::from_static(b"plain"))
        .await
        .expect("static text route registers");
    server
        .static_json("/static-json", Bytes::from_static(br#"{"ok":true}"#))
        .await
        .expect("static JSON route registers");
    let port = start(&server).await;

    let response = request(port, "GET", "/static-text", &[], b"");
    assert_eq!(response.status, 200);
    assert_eq!(response.text(), "plain");
    assert_eq!(response.header("content-type"), Some("text/plain; charset=utf-8"));

    let response = request(port, "GET", "/static-json", &[], b"");
    assert_eq!(response.status, 200);
    assert_eq!(response.text(), r#"{"ok":true}"#);
    assert_eq!(response.header("content-type"), Some("application/json"));

    let response = request(port, "GET", "/tests/metadata/value", &[], b"");
    assert_eq!(response.status, 201);
    assert_eq!(response.text(), "created");
    assert_eq!(response.header("content-type"), Some("application/json"));
    assert_eq!(response.header("x-custom"), Some("yes"));
    assert_eq!(response.header("bad header"), None);
    let cookies: Vec<_> = response
        .headers("set-cookie")
        .collect();
    assert_eq!(cookies, vec!["a=1; Path=/", "b=2; HttpOnly"]);

    let response = request(port, "GET", "/tests/metadata/empty", &[], b"");
    assert_eq!(response.status, 200);
    assert!(
        response
            .body
            .is_empty()
    );
    assert_eq!(response.header("content-type"), Some("text/plain; charset=utf-8"));

    // Static routes are registered for GET only.
    assert_eq!(request(port, "POST", "/static-text", &[], b"").status, 404);
}

#[allspark::test]
async fn body_limits_and_reusing_a_consumed_body() {
    let server = XenosServer::new();
    server
        .set_max_body_size(4)
        .await;

    let port = start(&server).await;

    let response = request(port, "POST", "/tests/body/limit", &[], b"four");
    assert_eq!(response.status, 200);
    assert_eq!(response.text(), "four");

    let response = request(port, "POST", "/tests/body/limit", &[], b"five!");
    assert_eq!(response.status, 413);
    assert_eq!(response.text(), "Payload Too Large");

    let response = request(port, "POST", "/tests/body/twice", &[], b"");
    assert_eq!(response.status, 500);
    assert_eq!(response.text(), "Request body already consumed");
}

#[allspark::test]
async fn default_and_custom_not_found_handlers() {
    let default_server = XenosServer::new();
    let default_port = start(&default_server).await;
    let response = request(default_port, "GET", "/missing", &[], b"");
    assert_eq!(response.status, 404);
    assert_eq!(response.text(), "404 Not Found");

    let custom_server = XenosServer::new();
    custom_server
        .set_not_found(Box::new(|req| {
            Box::pin(async move {
                json_response(&serde_json::json!({
                    "path": req.path(),
                    "method": req.method(),
                }))
                .status(404)
            })
        }))
        .await;
    let custom_port = start(&custom_server).await;

    let response = request(custom_port, "POST", "/missing?query=1", &[], b"");
    assert_eq!(response.status, 404);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&response.body).expect("valid JSON"),
        serde_json::json!({ "path": "/missing", "method": "POST" })
    );
}

#[allspark::test]
async fn serves_static_files_with_mime_index_and_cache() {
    let root = temp_dir("static");
    let public = root.join("public");
    let nested = public.join("nested");
    std::fs::create_dir_all(&nested).expect("create fixture dirs");
    std::fs::write(public.join("index.html"), b"<h1>home</h1>").expect("write index");
    std::fs::write(public.join("app.css"), b"body { color: red }").expect("write css");
    std::fs::write(nested.join("data.json"), br#"{"ok":true}"#).expect("write json");
    std::fs::write(public.join("unknown.oxide-ext"), b"binary").expect("write binary");
    std::fs::write(root.join("secret.txt"), b"secret").expect("write secret");

    let server = XenosServer::new();
    server
        .serve_static("/assets", public.clone())
        .await;
    server
        .serve_static("/", public.clone())
        .await;
    let port = start(&server).await;

    for path in ["/assets", "/assets/"] {
        let response = request(port, "GET", path, &[], b"");
        assert_eq!(response.status, 200);
        assert_eq!(response.text(), "<h1>home</h1>");
        assert_eq!(response.header("content-type"), Some("text/html"));
    }

    let response = request(port, "GET", "/assets/app.css", &[], b"");
    assert_eq!(response.status, 200);
    assert_eq!(response.header("content-type"), Some("text/css"));

    let response = request(port, "GET", "/assets/nested/data.json", &[], b"");
    assert_eq!(response.status, 200);
    assert_eq!(response.header("content-type"), Some("application/json"));
    assert_eq!(response.text(), r#"{"ok":true}"#);

    let response = request(port, "GET", "/assets/unknown.oxide-ext", &[], b"");
    assert_eq!(response.status, 200);
    assert_eq!(response.header("content-type"), Some("application/octet-stream"));

    // Root mount serves files not claimed by a more specific mount.
    let response = request(port, "GET", "/app.css", &[], b"");
    assert_eq!(response.status, 200);
    assert_eq!(response.header("content-type"), Some("text/css"));

    assert_eq!(request(port, "GET", "/assets/missing.txt", &[], b"").status, 404);
    assert_eq!(request(port, "POST", "/assets/app.css", &[], b"").status, 404);
    assert_eq!(request(port, "GET", "/assets/../secret.txt", &[], b"").status, 404);

    // Cached files are served from memory until the server restarts.
    std::fs::write(public.join("app.css"), b"changed").expect("update css");
    let response = request(port, "GET", "/assets/app.css", &[], b"");
    assert_eq!(response.text(), "body { color: red }");

    std::fs::remove_dir_all(&root).ok();
}

#[allspark::test]
async fn catch_all_and_escaped_brace_routes_extract_values() {
    let server = XenosServer::new();
    let port = start(&server).await;

    assert_eq!(
        request(port, "GET", "/tests/routes/catchall/files/a/b/c.txt", &[], b"").text(),
        "a/b/c.txt"
    );
    // `{{` and `}}` are literal braces in matchit; they are not parameters.
    let literal = request(port, "GET", "/tests/routes/literal/{id}", &[], b"");
    assert_eq!(literal.status, 200);
    assert_eq!(literal.text(), "none");
}

#[allspark::test]
async fn text_rejects_invalid_utf8_bodies() {
    let server = XenosServer::new();
    let port = start(&server).await;
    let response = request(port, "POST", "/tests/body/utf8", &[], &[0xff, 0xfe]);

    assert_eq!(response.status, 400);
    assert_eq!(response.text(), "Invalid UTF-8 body");
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
struct Payload {
    name: String,
    count: u32,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
struct Search {
    q: String,
    page: Option<u32>,
}

#[allspark::test]
async fn json_body_query_params_and_path_param_routes() {
    let server = XenosServer::new();
    let port = start(&server).await;

    let response = request(
        port,
        "POST",
        "/tests/extractors/json",
        &[("content-type", "application/json")],
        br#"{"name":"oxide","count":3}"#,
    );
    assert_eq!(response.status, 200);
    assert_eq!(
        serde_json::from_slice::<Payload>(&response.body).expect("valid JSON"),
        Payload {
            name: "oxide".to_string(),
            count: 3
        }
    );

    let response = request(port, "POST", "/tests/extractors/json", &[], b"not json");
    assert_eq!(response.status, 400);
    assert!(
        response
            .text()
            .contains("Invalid JSON body")
    );

    let response = request(port, "GET", "/tests/extractors/search?q=rust&page=2", &[], b"");
    assert_eq!(response.status, 200);
    assert_eq!(
        serde_json::from_slice::<Search>(&response.body).expect("valid JSON"),
        Search {
            q: "rust".to_string(),
            page: Some(2)
        }
    );

    assert_eq!(request(port, "GET", "/tests/extractors/search?page=2", &[], b"").status, 400);
    assert_eq!(
        request(port, "GET", "/tests/extractors/search?q=rust&page=bad", &[], b"").status,
        400
    );

    assert_eq!(request(port, "GET", "/tests/extractors/number/42", &[], b"").text(), "42");
    assert_eq!(
        request(port, "GET", "/tests/extractors/number/not-a-number", &[], b"").status,
        400
    );
}

#[allspark::test]
async fn static_routes_take_precedence_over_dynamic_routes() {
    let server = XenosServer::new();
    server
        .static_text("/tests/static-precedence/files/special", Bytes::from_static(b"special"))
        .await
        .expect("static route registers");

    let port = start(&server).await;
    assert_eq!(
        request(port, "GET", "/tests/static-precedence/files/special", &[], b"").text(),
        "special"
    );
    assert_eq!(
        request(port, "GET", "/tests/static-precedence/files/other", &[], b"").text(),
        "other"
    );
}

#[allspark::test]
async fn route_registration_reports_invalid_patterns() {
    let server = XenosServer::new();

    let error = server
        .route(
            "GET",
            "/{broken",
            Box::new(|_| Box::pin(async { XResponse::text("unreachable") })),
        )
        .await
        .expect_err("invalid route is rejected");
    assert!(matches!(error, XenosError::InvalidRoute { .. }));
    assert!(
        error
            .to_string()
            .contains("/{broken")
    );
    assert!(std::error::Error::source(&error).is_some());

    let io_error = XenosError::from(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied"));
    assert_eq!(io_error.to_string(), "denied");
    assert!(std::error::Error::source(&io_error).is_some());
}

#[test]
fn params_default_to_empty_and_request_helpers_are_borrowed() {
    let req = XRequest {
        parts: hyper::Request::builder()
            .uri("/plain")
            .body(())
            .expect("valid request")
            .into_parts()
            .0,
        body: None,
        max_body_bytes: 0,
        params: Params::new(),
        extensions: None,
    };

    assert_eq!(req.path(), "/plain");
    assert_eq!(req.param("missing"), None);
    assert!(
        req.param_pairs()
            .is_empty()
    );
    assert_eq!(ParamValue::new("id", 0..0).value("/"), Some(""));
}
