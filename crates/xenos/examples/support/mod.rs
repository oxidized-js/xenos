use xenos::{XNext, Request, Response};

pub async fn powered_by(req: Request, next: XNext) -> Response {
	let mut res = next.run(req).await;

	res.headers.get_or_insert_with(Vec::new).push(("x-powered-by".to_string(), "xenos".to_string()));
	res
}