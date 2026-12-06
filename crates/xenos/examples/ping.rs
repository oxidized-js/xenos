use xenos::{get, XResponse, XenosServer};

#[get("/")]
async fn ping() -> XResponse {
	XResponse::text("ok")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
	let rt = tokio::runtime::Builder::new_current_thread()
		.enable_all()
		.build()?;

	rt.block_on(async {
		let server = XenosServer::new();
		server.register_routes().await?;
		//server.static_text("/", "ok").await?;
		server.listen(8000).await?;

		std::future::pending::<()>().await;
		Ok(())
	})
}
