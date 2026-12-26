use xenos::{Request, Response, XNext, XenosServer, get};

async fn powered_by(req: Request, next: XNext) -> Response {
    let mut response = next.run(req).await;
    response
        .headers
        .get_or_insert_with(Vec::new)
        .push(("x-powered-by".to_string(), "xenos".to_string()));
    response
}

#[get("/", middleware = [powered_by])]
async fn home() -> &'static str {
    "Hello from Xenos"
}

#[allspark::main]
async fn main() -> xenos::Result<()> {
    let server = XenosServer::new();
    server.register_routes().await?;
    server.listen(3000).await
}
