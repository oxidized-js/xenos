//! Uses run_workers so every core binds its own SO_REUSEPORT socket and stays isolated (Rc/RefCell per core, zero locks)

use allspark::{spawn_local, TcpListener, UdpSocket, shutdown};


#[allspark::main(workers = 4)]
async fn main() -> std::io::Result<()> {
	let tcp = TcpListener::bind_reuse_port("0.0.0.0:9000")?;
	spawn_local(async move {
		while let Ok(mut stream) = tcp.accept().await {
			spawn_local(async move {
				let mut buf = [0u8; 512];
				if let Ok(n) = stream.read(&mut buf).await {
					let _ = stream.write_all(&buf[..n]).await;
				}
			});
		}
	});

	let udp = UdpSocket::bind_reuse_port("0.0.0.0:9001")?;
	spawn_local(async move {
		let mut buf = [0u8; 1500];
		while let Ok((n, peer)) = udp.recv_from(&mut buf).await {
			let _ = udp.send_to(&buf[..n], peer).await;
		}
	});

	shutdown().await.expect("TODO: panic message"); // All 4 workers wake on Ctrl+C and exit cleanly
	Ok(())
}

