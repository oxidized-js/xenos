//! Tower-style middleware for generic services and Hyper services.
//!
//! Enable the `tower` feature to use these layers.

use std::future::Future;
use std::task::{Context, Poll};
use tower_layer::Layer;
use tower_service::Service;

/// A generic middleware layer for Tower [`Service`] implementations.
///
/// The middleware receives the request and a single-use [`Next`] handle. It
/// can inspect or modify the request, call the inner service, modify the
/// response, or return a response without calling the inner service.
#[derive(Clone)]
pub struct MiddlewareLayer<F> {
    middleware: F,
}

impl<F> MiddlewareLayer<F> {
    /// Creates a middleware layer from an async request handler.
    ///
    /// The handler takes the request and a [`Next`] handle, and returns a
    /// future with the same response and error types as the wrapped service.
    pub fn new(middleware: F) -> Self {
        Self { middleware }
    }

    /// Wraps a Tower service with this middleware.
    pub fn layer<S>(&self, inner: S) -> MiddlewareService<S, F>
    where
        F: Clone,
    {
        MiddlewareService {
            inner,
            middleware: self
                .middleware
                .clone(),
        }
    }
}

impl<F: Clone, S> Layer<S> for MiddlewareLayer<F> {
    type Service = MiddlewareService<S, F>;

    fn layer(&self, inner: S) -> Self::Service {
        MiddlewareLayer::layer(self, inner)
    }
}

/// A Tower service produced by [`MiddlewareLayer`].
#[derive(Clone)]
pub struct MiddlewareService<S, F> {
    inner: S,
    middleware: F,
}

/// A single-use handle for invoking the wrapped Tower service.
///
/// Calling [`Next::run`] consumes this value, so middleware cannot
/// accidentally dispatch the same ready service more than once.
pub struct Next<S> {
    inner: S,
}

impl<S> Next<S> {
    /// Calls the ready inner service with the request.
    pub fn run<Request>(mut self, request: Request) -> <S as Service<Request>>::Future
    where
        S: Service<Request>,
    {
        self.inner
            .call(request)
    }
}

impl<S, F, Request, Fut> Service<Request> for MiddlewareService<S, F>
where
    S: Service<Request> + Clone,
    F: Fn(Request, Next<S>) -> Fut,
    Fut: Future<Output = Result<S::Response, S::Error>>,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = Fut;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner
            .poll_ready(cx)
    }

    fn call(&mut self, request: Request) -> Self::Future {
        // Keep the service whose readiness was just checked for this request.
        // The replacement clone will be checked by the next poll_ready call.
        let replacement = self
            .inner
            .clone();
        let ready_inner = std::mem::replace(&mut self.inner, replacement);
        (self.middleware)(request, Next { inner: ready_inner })
    }
}

/// A middleware layer for Hyper's `Service` trait.
///
/// Unlike Tower services, Hyper services do not have a readiness poll. The
/// middleware receives a clone of the inner service through [`HyperNext`].
#[derive(Clone)]
pub struct HyperMiddlewareLayer<F> {
    middleware: F,
}

impl<F> HyperMiddlewareLayer<F> {
    /// Creates a middleware layer for a Hyper service.
    pub fn new(middleware: F) -> Self {
        Self { middleware }
    }

    /// Wraps a Hyper service with this middleware.
    pub fn layer<S>(&self, inner: S) -> HyperMiddlewareService<S, F>
    where
        F: Clone,
    {
        HyperMiddlewareService {
            inner,
            middleware: self
                .middleware
                .clone(),
        }
    }
}

impl<F: Clone, S> Layer<S> for HyperMiddlewareLayer<F> {
    type Service = HyperMiddlewareService<S, F>;

    fn layer(&self, inner: S) -> Self::Service {
        HyperMiddlewareLayer::layer(self, inner)
    }
}

/// A Hyper service produced by [`HyperMiddlewareLayer`].
#[derive(Clone)]
pub struct HyperMiddlewareService<S, F> {
    inner: S,
    middleware: F,
}

/// A single-use handle for invoking the wrapped Hyper service.
pub struct HyperNext<S> {
    inner: S,
}

impl<S> HyperNext<S> {
    /// Calls the inner Hyper service with the request.
    pub fn run<Request>(self, request: Request) -> <S as hyper::service::Service<Request>>::Future
    where
        S: hyper::service::Service<Request>,
    {
        self.inner
            .call(request)
    }
}

impl<S, F, Request, Fut> hyper::service::Service<Request> for HyperMiddlewareService<S, F>
where
    S: hyper::service::Service<Request> + Clone,
    F: Fn(Request, HyperNext<S>) -> Fut,
    Fut: Future<Output = Result<S::Response, S::Error>>,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = Fut;

    fn call(&self, request: Request) -> Self::Future {
        (self.middleware)(
            request,
            HyperNext {
                inner: self
                    .inner
                    .clone(),
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyper::service::Service as HyperService;
    use hyper::{Request, Response};
    use std::convert::Infallible;
    use std::future::{Ready, ready};

    #[derive(Clone)]
    struct Echo;

    impl Service<String> for Echo {
        type Response = String;
        type Error = Infallible;
        type Future = Ready<Result<Self::Response, Self::Error>>;

        fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
            Poll::Ready(Ok(()))
        }

        fn call(&mut self, request: String) -> Self::Future {
            ready(Ok(request))
        }
    }

    #[derive(Clone)]
    struct HyperEcho;

    impl hyper::service::Service<Request<String>> for HyperEcho {
        type Response = Response<String>;
        type Error = Infallible;
        type Future = Ready<Result<Self::Response, Self::Error>>;

        fn call(&self, request: Request<String>) -> Self::Future {
            ready(Ok(Response::new(request.into_body())))
        }
    }

    #[test]
    fn generic_layer_wraps_tower_services() {
        let layer = MiddlewareLayer::new(|request: String, next: Next<Echo>| async move {
            let response = next
                .run(request)
                .await?;
            Ok(format!("wrapped: {response}"))
        });
        let mut service = layer.layer(Echo);
        let response = allspark::block_on(async {
            std::future::poll_fn(|cx| service.poll_ready(cx))
                .await
                .expect("inner service is ready");
            service
                .call("hello".to_owned())
                .await
        })
        .expect("inner service succeeds");

        assert_eq!(response, "wrapped: hello");
    }

    #[test]
    fn hyper_layer_wraps_hyper_services() {
        let layer = HyperMiddlewareLayer::new(|request: Request<String>, next: HyperNext<HyperEcho>| async move {
            let mut response = next
                .run(request)
                .await?;
            *response.body_mut() = format!("wrapped: {}", response.body());
            Ok(response)
        });
        let service = layer.layer(HyperEcho);
        let response =
            allspark::block_on(service.call(Request::new("hello".to_owned()))).expect("inner service succeeds");

        assert_eq!(response.into_body(), "wrapped: hello");
    }
}
