mod support;

use support::{request, start};
use xenos::{PathParam, XenosServer, get};

#[get("/{id}")]
async fn root_dynamic(PathParam(id): PathParam<String>) -> String {
    id
}

#[allspark::test]
async fn root_dynamic_route_extracts_value() {
    let server = XenosServer::new();

    let port = start(&server).await;

    assert_eq!(
        request(port, "GET", "/anything", &[], b"").text(),
        "anything"
    );
}
