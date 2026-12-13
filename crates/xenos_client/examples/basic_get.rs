use http::Uri;

#[allspark::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
   let uri = "https://example.com".parse::<Uri>().unwrap();

    let response = xenos_client::XenosClient::new()
        .get(uri)
        .await?;

	if response.status != 200 {
		eprint!("Error!");
	}

    println!("status: {}", response.status);
    println!("{}", response.text()?);
    Ok(())
}
