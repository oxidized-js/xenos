use xenos::{XResponse, XenosServer, get};

#[get("/")]
async fn ping() -> XResponse {
    XResponse::text("ok")
}

#[allspark::main(keep_alive)]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let server = XenosServer::new();
    server
        .register_routes()
        .await?;
    server
        .listen(8000)
        .await?;
    Ok(())
}
