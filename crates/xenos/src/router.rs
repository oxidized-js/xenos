use std::ops::Range;
use std::sync::OnceLock;

use crate::conn::{BoxFuture, ParamValue, Params, Request, Response, RouteCallback};
use bytes::Bytes;
use http::header::HeaderValue;
use http::{Method, StatusCode, Uri};

use crate::middleware::{MiddlewareFn, XNext};
use crate::server::FrozenServerState;
use crate::static_files::try_serve_static;

pub struct RegisteredRoute {
    pub method: &'static str,
    pub pattern: &'static str,
    pub handler: fn(Request) -> BoxFuture,
    pub middlewares: Option<&'static [MiddlewareFn]>,
}

inventory::collect!(RegisteredRoute);

pub enum RouteEntry {
    Static {
        status: StatusCode,
        content_type: HeaderValue,
        body: Bytes,
    },
    Dynamic(RouteCallback),
    WithMiddleware {
        handler: fn(Request) -> BoxFuture,
        middlewares: &'static [MiddlewareFn],
    },
}

pub(crate) struct Route {
    pub(crate) entry: RouteEntry,
    pub(crate) param_names: Vec<&'static str>,
}

#[allow(private_interfaces)]

pub async fn dispatch_request(
    method: Method,
    uri: Uri,
    raw_headers: Bytes,
    body: Bytes,
    state: &FrozenServerState,
) -> Response {
    let path = uri.path();

    let matched = state
        .routers
        .iter()
        .find(|e| e.0 == method)
        .and_then(|(_, router)| {
            router
                .at(path)
                .ok()
                .map(|m| (m.value, build_params(path, &m.params, m.value)))
        });

    if let Some((route, params)) = matched {
        let make_req = || Request {
            method,
            uri,
            raw_headers,
            headers_cache: OnceLock::new(),
            body,
            max_body_bytes: state.max_body_bytes,
            params,
            extensions: state
                .extensions
                .clone(),
        };

        return match &route.entry {
            RouteEntry::WithMiddleware {
                handler,
                middlewares,
            } => {
                XNext {
                    middlewares,
                    handler: *handler,
                }
                .run(make_req())
                .await
            }
            RouteEntry::Static {
                status,
                content_type,
                body,
            } => Response {
                status: Some(status.as_u16()),
                body: body.clone(),
                content_type: Some(content_type.clone()),
                headers: None,
                cookies: None,
            },
            RouteEntry::Dynamic(cb) => cb(make_req()).await,
        };
    }

    if !state
        .static_mounts
        .is_empty()
        && method == Method::GET
    {
        if let Some(res) = try_serve_static(&state.static_mounts, path).await {
            return res;
        }
    }

    if let Some(handler) = &state.not_found_handler {
        let req = Request {
            method,
            uri,
            raw_headers,
            headers_cache: OnceLock::new(),
            body,
            max_body_bytes: state.max_body_bytes,
            params: Params::new(),
            extensions: state
                .extensions
                .clone(),
        };

        return handler(req).await;
    }

    Response::text("404 Not Found").status(404)
}

fn build_params(path: &str, matched: &matchit::Params<'_, '_>, route: &Route) -> Params {
    let mut params = Params::new();

    for ((_, value), &name) in matched
        .iter()
        .zip(
            route
                .param_names
                .iter(),
        )
    {
        let range = range_in_path(path, value).expect("matchit param out of bounds");

        params.push(ParamValue::new(name, range));
    }

    params
}

fn range_in_path(path: &str, value: &str) -> Option<Range<usize>> {
    let start = (value.as_ptr() as usize).checked_sub(path.as_ptr() as usize)?;

    let end = start.checked_add(value.len())?;

    (end <= path.len()).then_some(start..end)
}

#[doc(hidden)]

pub fn parse_param_names(pattern: &str) -> Vec<&'static str> {
    pattern
        .split('{')
        .skip(1)
        .filter_map(|part| {
            part.split_once('}')
                .map(|(name, _)| name)
        })
        .filter(|name| !name.is_empty())
        .map(|name| {
            &*Box::leak(
                name.trim_start_matches('*')
                    .to_owned()
                    .into_boxed_str(),
            )
        })
        .collect()
}

#[allspark::test]

async fn basic_router() {
    let server = xenos::XenosServer::new();

    let response = server
        .get("/test", |_| async { Response::text("Hi!") })
        .await;

    server
        .listen(8000)
        .await
        .expect("");

    assert!(response.is_ok());
}
