//! Concurrent Client Fan-Out (JoinHandle + timeout + TLS)
//! Uses `#[allspark::main]` and JoinHandle to fetch multiple upstream endpoints concurrently on a single thread

use allspark::{spawn_local, timeout, TcpStream};

use allspark::tls::{TlsClientConfig, TlsStream};
use std::time::Duration;

#[allspark::main]
async fn main() -> std::io::Result<()> {
	let tls_cfg = TlsClientConfig::default();
	let targets = ["example.com", "rust-lang.org"];

	let mut handles = Vec::new();

	for host in targets {
		let cfg = tls_cfg.clone();
		handles.push(spawn_local(async move {
			timeout(Duration::from_secs(5), async {
				let addr = format!("{host}:443").parse().unwrap();

				let tcp = TcpStream::connect(addr).await?;

				let mut tls = TlsStream::connect(tcp, &cfg, host.to_string()).await?;

				tls.write_all(format!("GET / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes()).await?;

				let mut resp = Vec::new();
				let mut chunk = [0u8; 4096];

				loop {
					let n = tls.read(&mut chunk).await?;
					if n == 0 { break; }
					resp.extend_from_slice(&chunk[..n]);
				}
				Ok::<_, std::io::Error>(resp.len())
			}).await
		}));
	}

	for h in handles {
		println!("Fetched bytes: {:?}", h.await);
	}
	Ok(())
}
