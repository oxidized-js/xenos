# NOTE: This crate is a VERY rough work in progress!! DO NOT USE IN PRODUCTION YET!

# Xenos Client

An asynchronous HTTP/HTTPS client crate for [`Xenos`](https://crates.io/crates/xenos), built on Hyper and Tokio.

```rust
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let response = xenos_client::XenosClient::new()
        .get("http://127.0.0.1:8000/".parse()?)
        .await?;

    println!("{} {}", response.status, response.text()?);
    Ok(())
}
```

Use `XenosClient::send` to send requests with custom methods, headers, and bodies. `XenosResponse` exposes the status, headers, body bytes, and helpers for reading UTF-8 text or deserializing JSON. Both HTTP and HTTPS URLs are supported.
