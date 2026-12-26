use xenos::{Request, Response, XNext, XenosServer, get};

async fn add_header(req: Request, next: XNext) -> Response {
    let mut response = next.run(req).await;
    response
        .headers
        .get_or_insert_with(Vec::new)
        .push(("x-powered-by".to_string(), "xenos".to_string()));
    response
}

async fn add_version(req: Request, next: XNext) -> Response {
    let mut response = next.run(req).await;
    response
        .headers
        .get_or_insert_with(Vec::new)
        .push(("x-xenos-version".to_string(), env!("CARGO_PKG_VERSION").to_string()));
    response
}

#[get("/", middleware = [add_header, add_version])]
async fn home() -> &'static str {
    "Hello from Xenos"
}

#[allspark::main(keep_alive)]
async fn main() -> xenos::Result<()> {
    let server = XenosServer::new();
    server.register_routes().await?;
    server.listen(5050).await
}
