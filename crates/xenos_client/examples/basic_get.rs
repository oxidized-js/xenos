#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let uri = std::env::args().nth(1).unwrap_or_else(|| "http://127.0.0.1:8000/".to_owned()).parse()?;
    let response = xenos_client::XenosClient::new().get(uri).await?;

    println!("status: {}", response.status);
    println!("{}", response.text()?);
    Ok(())
}
