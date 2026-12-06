use bytes::Bytes;
use xenos::{XResponse, XenosServer};

#[tokio::main]
async fn main() -> xenos::Result<()> {
    let server = XenosServer::new();

    server.get("/", |_req| async move { XResponse::text(Bytes::from("Hi!")) }).await?;

    let port = 8000;
    server.listen(port).await?;
    println!("Server listening on http://localhost:{}", port);

    std::future::pending::<()>().await;

    Ok(())
}
