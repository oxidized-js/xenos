//! Sharded Actor / In-Memory Cache Across Cores (mpsc + oneshot)
//! Each core owns a shard of a HashMap (!Send, zero locks).
//! Any core routes a key to hash(key) % workers over a cross-core mpsc channel and awaits the reply via oneshot

use allspark::{channel, oneshot, run_workers, spawn_local, MpscSender, Sender};
use std::collections::HashMap;

#[derive(Debug)]
enum Cmd {
	Get { key: String, reply: Sender<Option<String>> },
	Set { key: String, val: String },
}

fn main() {
	let workers = 4;
	let mut tx_shards: Vec<MpscSender<Cmd>> = Vec::with_capacity(workers);
	let mut rx_shards = Vec::with_capacity(workers);

	for _ in 0..workers {
		let (tx, rx) = channel::<Cmd>();
		tx_shards.push(tx);
		rx_shards.push(Some(rx));
	}

	let rx_mutex = std::sync::Mutex::new(rx_shards);

	run_workers(workers, false, move |core_id| {
		let mut rx = rx_mutex.lock().unwrap()[core_id].take().unwrap();
		let shards = tx_shards.clone();

		async move {
			// Shard owner loop: lock-free local HashMap
			spawn_local(async move {
				let mut store = HashMap::new();
				while let Some(cmd) = rx.recv().await {
					match cmd {
						Cmd::Set { key, val } => { store.insert(key, val); }
						Cmd::Get { key, reply } => { let _ = reply.send(store.get(&key).cloned()); }
					}
				}
			});

			if core_id == 0 {
				let target_shard = "user:42".len() % workers;
				shards[target_shard].send(Cmd::Set {
					key: "user:42".into(),
					val: "Ada".into(),
				}).unwrap();

				let (reply_tx, reply_rx) = oneshot();
				shards[target_shard].send(Cmd::Get {
					key: "user:42".into(),
					reply: reply_tx,
				}).unwrap();

				println!("Shard value: {:?}", reply_rx.await.unwrap());
			}
		}
	});
}
