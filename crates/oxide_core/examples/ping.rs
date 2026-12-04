use oxide_core::{get, CoreResponse, CoreServer};

#[get("/")]
async fn ping() -> CoreResponse {
	CoreResponse::text("ok")
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
	let server = CoreServer::new();
	server.register_routes().await?;
	server.listen(8000).await?;

	std::future::pending::<()>().await;
	Ok(())
}