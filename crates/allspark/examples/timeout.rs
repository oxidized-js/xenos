#[allspark::main]
async fn main() {
    allspark::block_on(async {
        match allspark::timeout(std::time::Duration::from_secs(2), some_async_operation()).await {
            Ok(value) => println!("completed: {value:?}"),
            Err(_) => println!("operation timed out"),
        }
    });
}

async fn some_async_operation() -> &'static str {
    allspark::sleep(std::time::Duration::from_millis(50)).await;
    "done"
}
