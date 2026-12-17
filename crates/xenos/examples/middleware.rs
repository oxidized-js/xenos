use bytes::Bytes;
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response};
use std::convert::Infallible;
use xenos::middleware::{HyperMiddlewareLayer, HyperNext};

async fn add_header<S>(request: Request<Incoming>, next: HyperNext<S>) -> Result<Response<Full<Bytes>>, Infallible>
where
    S: hyper::service::Service<Request<Incoming>, Response = Response<Full<Bytes>>, Error = Infallible>,
{
    let mut response = next
        .run(request)
        .await?;
    response
        .headers_mut()
        .insert(
            hyper::header::HeaderName::from_static("x-powered-by"),
            hyper::header::HeaderValue::from_static("xenos"),
        );
    Ok(response)
}

fn main() -> std::io::Result<()> {
    let listener = std::net::TcpListener::bind("127.0.0.1:3000")?;
    listener.set_nonblocking(true)?;

    let inner = service_fn(|_request: Request<Incoming>| async {
        Ok::<_, Infallible>(Response::new(Full::new(Bytes::from_static(b"Hello!"))))
    });
    let layer = HyperMiddlewareLayer::new(add_header::<_>);
    let service = layer.layer(inner);

    allspark::run_worker(listener, move |io| {
        let service = service.clone();
        async move {
            if let Err(error) = http1::Builder::new()
                .serve_connection(io, service)
                .await
            {
                eprintln!("connection error: {error}");
            }
        }
    })
}
