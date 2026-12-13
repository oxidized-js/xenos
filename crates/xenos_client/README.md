# Xenos Client

An asynchronous HTTP/HTTPS client crate for [`Xenos`](https://crates.io/crates/xenos), built on Hyper and Allspark.

```rust
fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    allspark::block_on(async {
    let response = xenos_client::XenosClient::new()
        .get("http://127.0.0.1:8000/".parse()?)
        .await?;

    println!("{} {}", response.status, response.text()?);
        Ok(())
    })
}
```

Use `XenosClient::send` to send requests with custom methods, headers, and bodies. `XenosResponse` exposes the status, headers, body bytes, and helpers for reading UTF-8 text or deserializing JSON. Both HTTP and HTTPS URLs are supported.

Requests run on Allspark. Call the client's async methods from an active Allspark runtime such as `allspark::block_on`; DNS lookups are dispatched to a blocking worker thread.
