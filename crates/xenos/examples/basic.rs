use bytes::Bytes;
use xenos::{XResponse, XenosServer, get};

#[get("/")]
async fn basic_get() -> XResponse {
    XResponse::text(Bytes::from("Hi!"))
}

#[allspark::main]
async fn main() -> xenos::Result<()> {
    let server = XenosServer::new();
    let port = 8000;
    server
        .register_routes()
        .await?;
    server
        .listen(port)
        .await?;
    println!("Server listening on http://localhost:{}", port);
    Ok(())
}
