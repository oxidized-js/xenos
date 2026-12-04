use oxide_core::{CoreResponse, CoreServer};

#[tokio::main]
async fn main() -> oxide_core::Result<()> {
    let server = CoreServer::new();

    server
        .get("/users/{id}", |req| async move {
            let id = req.param("id").unwrap_or("1");
            // Set a default value
            let role = req.query_param("role").unwrap_or("member");

            CoreResponse::json(format!(r#"{{"id":"{id}","role":"{role}"}}"#))
        })
        .await?;

    let port = 8000;
    server.listen(port).await?;
    println!("Server listening on http://localhost:{}/users", port);

    std::future::pending::<()>().await;

    Ok(())
}
