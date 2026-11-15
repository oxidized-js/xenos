use anyhow::Result;
use oxide::client_lib::Client;

#[tokio::main]
async fn main() -> Result<()> {
	let client = Client::new()?;

	let res = client
		.fetch("https://httpbin.org".to_string(), None)
		.await?;

	println!("Status: {}", res.status);
	println!("Body:\n{}", String::from_utf8_lossy(&res.body));

	Ok(())
}