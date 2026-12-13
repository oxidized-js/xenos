use criterion::{Criterion, criterion_group, criterion_main};
use matchit::Router;
use std::future::Future;
use std::hint::black_box;
use std::pin::pin;
use std::task::{Context, Poll, Waker};
use xenos::{FromXRequest, ParamValue, Params, PathParam, XRequest};

fn static_router() -> Router<usize> {
    let mut router = Router::new();
    for i in 0..100 {
        router
            .insert(format!("/static/route/{i}"), i)
            .expect("valid static route");
    }
    router
}

fn dynamic_router() -> Router<usize> {
    let mut router = Router::new();
    for i in 0..100 {
        router
            .insert(format!("/users{i}/{{id}}/posts/{{post}}"), i)
            .expect("valid dynamic route");
    }
    router
}

fn bench_router_match(c: &mut Criterion) {
    let static_router = static_router();
    c.bench_function("router_match/static", |b| {
        b.iter(|| {
            let matched = static_router
                .at(black_box("/static/route/42"))
                .expect("static route matches");
            black_box(matched.value);
        });
    });

    let dynamic_router = dynamic_router();
    c.bench_function("router_match/dynamic", |b| {
        b.iter(|| {
            let matched = dynamic_router
                .at(black_box("/users42/123/posts/456"))
                .expect("dynamic route matches");
            black_box(matched.value);
        });
    });
}

fn build_params(path: &str, matched: &matchit::Params<'_, '_>) -> Params {
    let names: [&'static str; 2] = ["id", "post"];
    let mut params = Params::new();
    let base = path.as_ptr() as usize;

    for ((_, value), name) in matched
        .iter()
        .zip(names)
    {
        let start = value.as_ptr() as usize - base;
        params.push(ParamValue::new(name, start..start + value.len()));
    }

    params
}

fn bench_params_build(c: &mut Criterion) {
    let router = dynamic_router();
    let path = "/users42/123/posts/456";
    let matched = router
        .at(path)
        .expect("dynamic route matches");

    c.bench_function("params/build", |b| {
        b.iter(|| black_box(build_params(black_box(path), &matched.params)));
    });
}

fn bench_params_lookup(c: &mut Criterion) {
    let path = "/users/42/posts/7";
    let id_start = path
        .find("42")
        .expect("test path contains id");
    let post_start = path
        .find('7')
        .expect("test path contains post");

    let mut params = Params::new();
    params.push(ParamValue::new("id", id_start..id_start + 2));
    params.push(ParamValue::new("post", post_start..post_start + 1));

    let (parts, _) = hyper::Request::builder()
        .uri(path)
        .body(())
        .expect("valid request")
        .into_parts();
    let request = XRequest {
        parts,
        body: None,
        max_body_bytes: 0,
        params,
        extensions: None,
    };

    c.bench_function("params/lookup", |b| {
        b.iter(|| black_box(request.param(black_box("post"))));
    });
}

fn poll_once<F: Future>(future: F) -> F::Output {
    let waker = Waker::noop();
    let mut context = Context::from_waker(waker);
    let mut future = pin!(future);
    match future
        .as_mut()
        .poll(&mut context)
    {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("extractor returned Pending"),
    }
}

fn bench_extract_path_param(c: &mut Criterion) {
    let path = "/users/42";
    let start = path
        .find("42")
        .expect("test path contains id");

    let mut params = Params::new();
    params.push(ParamValue::new("id", start..start + 2));

    let (parts, _) = hyper::Request::builder()
        .uri(path)
        .body(())
        .expect("valid request")
        .into_parts();
    let mut request = XRequest {
        parts,
        body: None,
        max_body_bytes: 0,
        params,
        extensions: None,
    };

    c.bench_function("extract/path_param", |b| {
        b.iter(|| {
            black_box(poll_once(<PathParam<u64> as FromXRequest>::from_x_request(
                &mut request,
                0,
            )))
        });
    });
}

criterion_group!(
    benches,
    bench_router_match,
    bench_params_build,
    bench_params_lookup,
    bench_extract_path_param
);
criterion_main!(benches);
