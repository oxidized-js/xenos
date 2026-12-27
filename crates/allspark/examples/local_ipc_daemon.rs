//! Local IPC Daemon (UnixListener + spawn_blocking)
//!
//! Combines UnixListener for zero-TCP-overhead local control sockets with spawn_blocking for synchronous disk/SQLite work:

use allspark::{spawn_blocking, spawn_local, UnixListener};

#[allspark::main]
async fn main() -> std::io::Result<()> {
	let listener = UnixListener::bind("/tmp/allspark.sock")?;
	loop {
		let mut conn = listener.accept().await?;
		spawn_local(async move {
			let mut buf = [0u8; 256];
			if let Ok(n) = conn.read(&mut buf).await {
				let payload = buf[..n].to_vec();
				let digest = spawn_blocking(move || payload.len()).await;
				let _ = conn.write_all(format!("bytes={digest}\n").as_bytes()).await;
			}
		});
	}
}
