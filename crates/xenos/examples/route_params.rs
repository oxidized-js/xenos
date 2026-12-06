use xenos::{XResponse, XenosServer};

#[tokio::main]
async fn main() -> xenos::Result<()> {
    let server = XenosServer::new();

    server
        .get("/users/{id}", |req| async move {
            let id = req.param("id").unwrap_or("1");
            // Set a default value
            let role = req
                .query_param("role")
                .unwrap_or(std::borrow::Cow::Borrowed("member"));

            XResponse::json(format!(r#"{{"id":"{id}","role":"{role}"}}"#))
        })
        .await?;

    let port = 8000;
    server.listen(port).await?;
    println!("Server listening on http://localhost:{}/users", port);

    std::future::pending::<()>().await;

    Ok(())
}
