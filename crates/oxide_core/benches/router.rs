use criterion::{criterion_group, criterion_main, Criterion};
use oxide_core::{IntoCoreResponse, Json};
use serde::Serialize;

#[derive(Serialize)]
struct User {
	id: u64,
	name: &'static str,
}

fn bench_json_response(c: &mut Criterion) {
	c.bench_function("serialize_json_response", |b| {
		b.iter(|| {
			let res = Json(User {
				id: std::hint::black_box(42),
				name: std::hint::black_box("Matt"),
			})
				.into_core_response();
			std::hint::black_box(res);
		});
	});
}

criterion_group!(benches, bench_json_response);
criterion_main!(benches);
