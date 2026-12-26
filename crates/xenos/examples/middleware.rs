use xenos::{XenosServer, get};
mod support;

pub use support::{powered_by};

/// Optional omitted -> `middlewares: None`
#[get("/hello")]
async fn hello() -> &'static str {
    "Hello!"
}

/// Optional provided -> `middlewares: Some(&[...])`
#[get("/admin", middleware = [powered_by])]
async fn admin() -> &'static str {
    "Admin!"
}

#[allspark::main(keep_alive)]
async fn main() -> xenos::Result<()> {
    let port = 8000;

    let server = XenosServer::new();

    server.register_routes().await?;

    server.listen(port).await?;

    println!("Server listening on http://localhost:{}", port);

    Ok(())
}
