use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};
use xenos::{Json, JsonBody, PathParam, XenosServer, get, post};

#[derive(Serialize, Deserialize, ToSchema)]

struct User {
    id: u64,
    name: String,
}

#[derive(Deserialize, ToSchema)]

struct CreateUser {
    name: String,
}

#[utoipa::path(
	get,
	path = "/users/{id}",
	params(("id" = u64, Path, description = "User ID")),
	responses((status = 200, description = "Found user", body = User))
)]
#[get("/users/{id}")]

async fn get_user(PathParam(id): PathParam<u64>) -> Json<User> {
    Json(User {
        id,
        name: "Alice".into(),
    })
}

#[utoipa::path(
    post,
    path = "/users",
    request_body = CreateUser,
    responses((status = 201, description = "Created user", body = User))
)]
#[post("/users")]

async fn create_user(JsonBody(payload): JsonBody<CreateUser>) -> (u16, Json<User>) {
    (
        201,
        Json(User {
            id: 1,
            name: payload.name,
        }),
    )
}

#[derive(OpenApi)]
#[openapi(paths(get_user, create_user), components(schemas(User, CreateUser)))]

struct ApiDoc;

#[allspark::main(keep_alive)]

async fn main() -> xenos::Result<()> {
    let port = 8000;

    let server = XenosServer::new();

    server
        .register_routes()
        .await?;

    server
        .mount_open_api(
            ApiDoc::openapi(),
            "/docs",
            "/openapi.json",
            Some("openapi.json"),
        )
        .await?;

    server
        .listen(port)
        .await?;

    println!("Server listening on http://localhost:{}", port);

    Ok(())
}
