use bytes::Bytes;
use oxide_core::{CoreResponse, CoreServer};

#[tokio::main]
async fn main() -> oxide_core::Result<()> {
    let server = CoreServer::new();

    server.get("/", |_req| async move { CoreResponse::text(Bytes::from("Hi!")) }).await?;

    let port = 8000;
    server.listen(port).await?;
    println!("Server listening on http://localhost:{}", port);

    std::future::pending::<()>().await;

    Ok(())
}
