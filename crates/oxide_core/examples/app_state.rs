use oxide_core::{get, CoreServer, Json, PathParam, State};
use serde::Serialize;

struct AppConfig {
	app_name: String,
}

#[derive(Serialize)]
struct Info {
	app: String,
	user_id: u64,
}

#[get("/users/{id}/info")]
async fn user_info(State(cfg): State<AppConfig>, PathParam(id): PathParam<u64>) -> Json<Info> {
	Json(Info {
		app: cfg.app_name.clone(), // or access directly via `cfg.app_name` thanks to `Deref`!
		user_id: id,
	})
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
	let port = 8000;
	let server = CoreServer::new();
	server.manage(AppConfig { app_name: String::from("Oxide") }).await;
	server.register_routes().await?;
	server.listen(8000).await?;

	println!("Server listening on http://localhost:{}", port);
	std::future::pending::<()>().await;
	Ok(())
}
