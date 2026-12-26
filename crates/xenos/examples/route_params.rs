use serde::{Deserialize, Serialize};
use xenos::{ApiError, Error, Json, JsonBody, PathParam, XenosServer, get, post};

#[derive(Debug, Error, ApiError)]

pub enum AppError {
    #[error("User {0} not found")]
    #[api(status = 404, code = "USER_NOT_FOUND")]
    NotFound(u64),
}

#[derive(Serialize, Deserialize)]

struct User {
    id: u64,
    name: String,
}

#[get("/users/{id}")]

async fn get_user(PathParam(id): PathParam<u64>) -> Result<Json<User>, AppError> {
    if id == 0 {
        return Err(AppError::NotFound(id));
    }

    Ok(Json(User {
        id,
        name: String::from("Matt"),
    }))
}

#[post("/users")]

async fn create_user(JsonBody(user): JsonBody<User>) -> Json<User> {
    Json(user)
}

#[allspark::main]

async fn main() -> xenos::Result<()> {
    let server = XenosServer::new();

    let port = 8000;

    server
        .register_routes()
        .await?;

    server
        .listen(port)
        .await?;

    println!("Server listening on http://localhost:{}/users", port);

    Ok(())
}
