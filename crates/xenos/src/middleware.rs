//! ```
#![doc = include_str!("../examples/middleware.rs")]
//! ```

use crate::conn::{BoxFuture, Request};

pub type MiddlewareFn = fn(Request, XNext) -> BoxFuture;

pub struct XNext {
    pub(crate) middlewares: &'static [MiddlewareFn],
    pub(crate) handler: fn(Request) -> BoxFuture,
}

impl XNext {
    pub fn run(self, req: Request) -> BoxFuture {
        match self
            .middlewares
            .split_first()
        {
            Some((first, rest)) => first(
                req,
                XNext {
                    middlewares: rest,
                    handler: self.handler,
                },
            ),
            None => (self.handler)(req),
        }
    }
}

#[cfg(test)]
mod tests {

    use xenos::{Request, Response, XenosServer, get};

    use super::*;

    async fn powered_by(req: Request, next: XNext) -> Response {
        let mut res = next
            .run(req)
            .await;

        res.headers
            .get_or_insert_with(Vec::new)
            .push(("x-powered-by".to_string(), "xenos".to_string()));

        res
    }

    #[get("/auth", middleware = [powered_by])]
    async fn run_basic() -> Response {
        Response::text("top-secret")
    }

    #[allspark::test]
    async fn return_generic_string() {
        let server = XenosServer::new();

        server
            .register_routes()
            .await
            .expect("");

        server
            .listen(8000)
            .await
            .expect("");
    }
}
