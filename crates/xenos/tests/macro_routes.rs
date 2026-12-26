mod support;

use serde::{Deserialize, Serialize};
use support::{request, start};
use xenos::{ApiError, Json, JsonBody, PathParam, State, XenosServer, get, post};

#[derive(Clone)]
struct Config {
    app: String,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
struct MacroUser {
    id: u64,
    app: String,
}

#[get("/macro/users/{id}")]
async fn macro_user(State(config): State<Config>, PathParam(id): PathParam<u64>) -> Json<MacroUser> {
    Json(MacroUser {
        id,
        app: config
            .app
            .clone(),
    })
}

#[post("/macro/users")]
async fn macro_create(JsonBody(user): JsonBody<MacroUser>) -> Json<MacroUser> {
    Json(user)
}

#[post("/macro/users/created")]
async fn macro_create_with_status(JsonBody(user): JsonBody<MacroUser>) -> (u16, Json<MacroUser>) {
    (201, Json(user))
}

#[derive(Debug, ApiError)]
enum MacroError {
    #[api(status = 404, code = "MISSING")]
    Missing(u64),
    #[api(status = 409, code = "CONFLICT", msg = "custom conflict")]
    Conflict,
}

impl std::fmt::Display for MacroError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing(id) => write!(formatter, "missing {id}"),
            Self::Conflict => write!(formatter, "conflict"),
        }
    }
}

#[get("/macro/error/{id}")]
async fn macro_error(PathParam(id): PathParam<u64>) -> Result<Json<MacroUser>, MacroError> {
    match id {
        0 => Err(MacroError::Missing(0)),
        1 => Err(MacroError::Conflict),
        _ => Ok(Json(MacroUser {
            id,
            app: "Xenos".to_string(),
        })),
    }
}

#[allspark::test]
async fn macro_routes_state_json_body_and_api_errors() {
    let server = XenosServer::new();
    server
        .manage(Config {
            app: "Xenos".to_string(),
        });
    let port = start(&server).await;

    let response = request(port, "GET", "/macro/users/42", &[], b"");
    assert_eq!(response.status, 200);
    assert_eq!(
        serde_json::from_slice::<MacroUser>(&response.body).expect("valid JSON"),
        MacroUser {
            id: 42,
            app: "Xenos".to_string()
        }
    );

    let response = request(
        port,
        "POST",
        "/macro/users",
        &[("content-type", "application/json")],
        br#"{"id":7,"app":"Client"}"#,
    );
    assert_eq!(response.status, 200);
    assert_eq!(
        serde_json::from_slice::<MacroUser>(&response.body).expect("valid JSON"),
        MacroUser {
            id: 7,
            app: "Client".to_string()
        }
    );

    let response = request(
        port,
        "POST",
        "/macro/users/created",
        &[("content-type", "application/json")],
        br#"{"id":8,"app":"Created"}"#,
    );
    assert_eq!(response.status, 201);
    assert_eq!(
        serde_json::from_slice::<MacroUser>(&response.body).expect("valid JSON"),
        MacroUser {
            id: 8,
            app: "Created".to_string()
        }
    );

    let response = request(port, "GET", "/macro/error/0", &[], b"");
    assert_eq!(response.status, 404);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&response.body).expect("valid JSON"),
        serde_json::json!({
            "error": {
                "code": "MISSING",
                "message": "missing 0"
            }
        })
    );

    let response = request(port, "GET", "/macro/error/1", &[], b"");
    assert_eq!(response.status, 409);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&response.body).expect("valid JSON"),
        serde_json::json!({
            "error": {
                "code": "CONFLICT",
                "message": "custom conflict"
            }
        })
    );

    let response = request(port, "GET", "/macro/error/2", &[], b"");
    assert_eq!(response.status, 200);
    assert_eq!(
        serde_json::from_slice::<MacroUser>(&response.body).expect("valid JSON"),
        MacroUser {
            id: 2,
            app: "Xenos".to_string()
        }
    );
}
