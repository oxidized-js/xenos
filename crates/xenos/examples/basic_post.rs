use xenos::{XResponse, XenosServer};

#[tokio::main]
async fn main() -> xenos::Result<()> {
    let server = XenosServer::new();

	server
		.post("/echo", |mut req| async move {
			let body = req.text().await.unwrap_or_else(|_| "<binary payload>".to_string());
			XResponse::text(format!("Received: {body}")).status(201)
		})
		.await?;

    let port = 8000;
    server.listen(port).await?;
    println!("Server listening on http://localhost:{}/echo", port);

    std::future::pending::<()>().await;

    Ok(())
}
