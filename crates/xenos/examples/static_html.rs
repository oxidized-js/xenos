use xenos::XenosServer;

#[allspark::main(keep_alive)]
async fn main() -> xenos::Result<()> {
    let xenos = XenosServer::new();

    xenos
        .static_html("/hello", "<h1>Hello, world!</h1>")
        .await?;

    let port = 8005;
    xenos
        .listen(port)
        .await?;

    println!("Server listening on http://localhost:{}/hello", port);
    Ok(())
}
