use xenos::{Response, XenosServer, get};

#[get("/")]
async fn ping() -> Response {
    Response::text("ok")
}

#[allspark::main(keep_alive)]
async fn main() -> xenos::Result<()> {
    let server = XenosServer::new();

    server
        .register_routes()
        .await?;

    server
        .listen(8000)
        .await?;

    Ok(())
}
