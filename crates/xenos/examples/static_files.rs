use std::path::PathBuf;

use xenos::XenosServer;

#[allspark::main(keep_alive)]
async fn main() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/static_files");
    assert!(
        path.is_dir(),
        "static files directory does not exist: {}",
        path.display()
    );

    let port = 8000;
    let server = XenosServer::new();
    server.serve_static("/files", path).await.expect("failed to mount static files");
    server.listen(port).await.expect("failed to start server");

    println!("Server listening; try http://localhost:{port}/files");
}
