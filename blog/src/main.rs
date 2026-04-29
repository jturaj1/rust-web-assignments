use serde::{Deserialize, Serialize};
use axum::{
    extract::{Path, State},
    routing::{delete, post, get, put},
    http::StatusCode,
    Json, Router,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use uuid::Uuid;

#[derive(Clone)]
struct AppState {
    posts: Arc<Mutex<HashMap<String, Post>>>,
}

#[derive(Serialize, Debug, Clone)]
struct PostModel{
    title: String,
    slug: String,
    id: String,
    content_markdown: String,
    created_at_unix: u64,
}

#[derive(Clone, Debug)]
struct Post {
    title: String,
    id: Uuid,
    slug: String,
    content_markdown: String,
    created_at_unix: u64,
}

impl From<Post> for PostModel {
    fn from(p: Post) -> Self {
        Self {
            id: p.id.to_string(),
            title: p.title,
            slug: p.slug,
            content_markdown: p.content_markdown,
            created_at_unix: p.created_at_unix,
        }
    }
}

#[derive(Deserialize, Debug)]
struct PostCreate {
    title: String,
    slug: String,
    content_markdown: String,
}

#[derive(Deserialize, Debug)]
struct PostUpdate {
    title: Option<String>,
    slug: Option<String>,
    content_markdown: Option<String>,
}

#[tokio::main]
async fn main() {
    let state = AppState {
        posts: Arc::new(Mutex::new(HashMap::new())),
    };

    let app = Router::new()
        .route("/posts", get(get_posts).post(create_post))
        .route("/posts/{slug}", get(get_post_id).put(update_post).delete(delete_post))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000")
        .await
        .unwrap();

    axum::serve(listener, app)
        .await
        .unwrap();
}

async fn get_posts(State(state): State<AppState>) -> Json<Vec<PostModel>> {
    let posts = state.posts.lock().unwrap();
    let mut values: Vec<PostModel> = posts.values().cloned().map(PostModel::from).collect();
    values.sort_by_key(|p| p.created_at_unix);
    Json(values)
}

async fn get_post_id(State(state): State<AppState>, Path(slug): Path<String>) -> Result<Json<PostModel>, StatusCode> {
    let posts = state.posts.lock().unwrap();
    let post = posts.get(&slug).cloned().ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(post.into()))
}

async fn delete_post(State(state): State<AppState>, Path(slug): Path<String>) -> StatusCode {
    let mut posts = state.posts.lock().unwrap();
    if posts.remove(&slug).is_some() {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}

async fn update_post(State(state): State<AppState>, Path(slug): Path<String>, Json(payload): Json<PostUpdate>) -> Result<Json<PostModel>, StatusCode> {
    let mut posts = state.posts.lock().unwrap();
    let mut post = posts.remove(&slug).ok_or(StatusCode::NOT_FOUND)?;

    if let Some(title) = payload.title {
        post.title = title;
    }
    if let Some(content_markdown) = payload.content_markdown {
        post.content_markdown = content_markdown;
    }
    let new_slug = payload.slug.unwrap_or(post.slug.clone());
    if new_slug != slug && posts.contains_key(&new_slug) {
        posts.insert(slug, post);
        return Err(StatusCode::CONFLICT);
    }
    post.slug = new_slug.clone();
    posts.insert(new_slug, post.clone());

    Ok(Json(post.into()))
}

async fn create_post(State(state): State<AppState>, Json(payload): Json<PostCreate>) -> Result<(StatusCode, Json<PostModel>), StatusCode> {
    if payload.slug.trim().is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut posts = state.posts.lock().unwrap();
    if posts.contains_key(&payload.slug) {
        return Err(StatusCode::CONFLICT);
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let post = Post {
        id: Uuid::new_v4(),
        title: payload.title,
        slug: payload.slug.clone(),
        content_markdown: payload.content_markdown,
        created_at_unix: now,
    };

    posts.insert(payload.slug, post.clone());
    Ok((StatusCode::CREATED, Json(post.into())))
}
