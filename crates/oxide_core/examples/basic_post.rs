use oxide_core::{CoreResponse, CoreServer};

#[tokio::main]
async fn main() -> oxide_core::Result<()> {
    let server = CoreServer::new();

    server
        .post("/echo", |req| async move {
            let body = req.text().unwrap_or("<binary payload>");
            CoreResponse::text(format!("Received: {body}")).status(201)
        })
        .await?;

    let port = 8000;
    server.listen(port).await?;
    println!("Server listening on http://localhost:{}/echo", port);

    std::future::pending::<()>().await;

    Ok(())
}
