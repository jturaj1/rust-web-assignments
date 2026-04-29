use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    env,
};
use dotenv::dotenv;

use axum::{
    extract::{multipart::Multipart, Path, State},
    http::StatusCode,
    routing::{get, post, patch},
    Json, Router,
};

use sqlx::{PgPool, Pool, postgres::PgPoolOptions};
use serde::{Deserialize, Serialize};
use tower_http::services::ServeDir;

#[derive(Clone)]
struct AppState {
    pool: PgPool,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
struct UserProfile {
    username: String,
    bio: String,
    id: i64,
    pfp: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CreateUserProfile {
    username: String,
    bio: String,
    pfp: Option<String>,
}

#[derive(Deserialize, Debug)]
struct UpdateBio {
    username: Option<String>,
    bio: Option<String>,
}

#[tokio::main]
async fn main() -> Result<(), sqlx::Error> {
    dotenv().ok();
    tokio::fs::create_dir_all("static/uploads").await.unwrap();
    let database_url = env::var("DATABASE_URL").expect("DATABASE_URL invalid");
    let pool = PgPoolOptions::new().connect(&database_url).await?;


    /* let mut initial = HashMap::new();
    initial.insert(
        "john_doe".to_string(),
        UserProfile {
            username: "john_doe".to_string(),
            bio: "Software engineer and Axum fan.".to_string(),
            pfp: None,
        },
    ); */

    let state = AppState {
        pool: pool.clone(),
    };

    let app = Router::new()
        .route("/profiles", get(get_users).post(create_user_profile))
        .route("/profiles/{id}", get(get_user_profile).patch(update_bio))
        .route("/profiles/{id}/upload-pfp", post(upload_pfp))
        .nest_service("/static", ServeDir::new("static"))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000")
        .await
        .unwrap();

    axum::serve(listener, app)
        .await
        .unwrap();

    Ok(())
}

async fn get_users(State(state): State<AppState>) -> Result<Json<Vec<UserProfile>>, StatusCode> {
    let profiles = sqlx::query_as!(UserProfile, "SELECT id, username, bio, pfp FROM user_profiles")
        .fetch_all(&state.pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(profiles))
}


async fn create_user_profile(State(state): State<AppState>, Json(payload): Json<CreateUserProfile>) -> Result<Json<UserProfile>, StatusCode> {
    let profile = sqlx::query_as::<_, UserProfile>(
        "INSERT INTO user_profiles (username, bio, pfp)
        VALUES ($1, $2, $3)
        RETURNING id, username, bio, pfp"
        )
        .bind(&payload.username)
        .bind(&payload.bio)
        .bind(&payload.pfp)
        .fetch_one(&state.pool)
        .await
        .map_err(|e| {
            if let Some(db_err) = e.as_database_error() {
                if db_err.is_unique_violation() {
                    return StatusCode::CONFLICT;
                }
            }
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    Ok(Json(profile))
}


async fn get_user_profile(State(state): State<AppState>, Path(id): Path<i64>) -> Result<Json<UserProfile>, StatusCode> {
    let profile = sqlx::query_as::<_, UserProfile>(
        "SELECT id, username, bio, pfp FROM user_profiles WHERE id = $1"
        )
        .bind(id)
        .fetch_optional(&state.pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(profile))
}


async fn update_bio(State(state): State<AppState>, Path(id): Path<i64>, Json(payload): Json<UpdateBio>) -> Result<Json<UserProfile>, StatusCode> {
    let profile = sqlx::query_as::<_, UserProfile>(
        "UPDATE user_profiles
        SET
            username = COALESCE($1, username),
            bio = COALESCE($2, bio)
        WHERE id = $3
        RETURNING id, username, bio, pfp"
        )
        .bind(payload.username)
        .bind(payload.bio)
        .bind(id)
        .fetch_optional(&state.pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(profile))

}


async fn upload_pfp(State(state): State<AppState>, Path(id): Path<i64>, mut multipart: Multipart) -> Result<Json<UserProfile>, StatusCode> {
    let profile = sqlx::query_as!(UserProfile, "SELECT id, username, bio, pfp FROM user_profiles WHERE id = $1", id)
        .fetch_optional(&state.pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    let username = profile.username;

    let mut saved_path: Option<PathBuf> = None;

    while let Some(field) = multipart.next_field().await.map_err(|_| StatusCode::BAD_REQUEST)? {
        {
            let name = field.name().unwrap_or("").to_string();
            if name != "file" {
                continue;
            }
        }

        let file_name = field.file_name().unwrap_or("upload.bin").to_string();
        let content_type = field.content_type().unwrap_or("").to_string();

        let file_path = PathBuf::from(&file_name);
        let ext = file_path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                match content_type.as_str() {
                    "image/jpeg" => "jpg".to_string(),
                    "image/png" => "png".to_string(),
                    "image/webp" => "webp".to_string(),
                    _ => "bin".to_string(),
                }
            });

        let target = PathBuf::from(format!("static/uploads/{}.{}", username, ext));
        let data = field.bytes().await.map_err(|_| StatusCode::BAD_REQUEST)?;
        tokio::fs::write(&target, data).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        saved_path = Some(target);
        break;
    }

    let saved_path = saved_path.ok_or(StatusCode::BAD_REQUEST)?;
    let pfp_url = format!("/static/uploads/{}", saved_path.file_name().unwrap().to_string_lossy());

    let profile = sqlx::query_as::<_, UserProfile>(
        "UPDATE user_profiles SET pfp = $1 WHERE id = $2 RETURNING id, username, bio, pfp"
        )
        .bind(pfp_url)
        .bind(id)
        .fetch_one(&state.pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(profile))
}

