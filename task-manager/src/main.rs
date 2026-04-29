use serde::{Serialize, Deserialize};
use axum::{
    extract::{Path, State},
    routing::{post, get},
    http::StatusCode,
    Json, Router
};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
struct AppState {
    tasks: Arc<Mutex<Vec<Task>>>,
}

#[derive(Clone, Debug, Serialize)]
struct Task {
    id: u64,
    title: String,
    user_email: String,
    completed: bool,
}

#[derive(Debug, Deserialize)]
struct CreateTask {
    title: String,
    user_email: String,
}

#[tokio::main]
async fn main() {
    let state = AppState {
        tasks: Arc::new(Mutex::new(Vec::new())),
    };

    let app = Router::new()
        .route("/tasks", get(get_tasks).post(create_task))
        .route("/tasks/{id}/complete", post(complete_task))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000")
        .await
        .unwrap();

    axum::serve(listener, app).await.unwrap();
}

async fn get_tasks(State(state): State<AppState>) -> Json<Vec<Task>> {
    let tasks = state.tasks.lock().unwrap();
    Json(tasks.clone())
}

async fn create_task(State(state): State<AppState>, Json(payload): Json<CreateTask>) -> (StatusCode, Json<Task>) {
    let mut tasks = state.tasks.lock().unwrap();
    let next_id = tasks.last().map(|t| t.id + 1).unwrap_or(1);

    let task = Task {
        id: next_id,
        title: payload.title,
        user_email:payload.user_email,
        completed: false,
    };
    tasks.push(task.clone());
    (StatusCode::CREATED, Json(task))
}

async fn complete_task(State(state): State<AppState>, Path(id): Path<u64>) -> Result<Json<Task>, StatusCode> {
    let mut tasks = state.tasks.lock().unwrap();
    let task = tasks.iter_mut().find(|t| t.id == id).ok_or(StatusCode::NOT_FOUND)?;

    if task.completed {
        return Ok(Json(task.clone()));
    }
    task.completed = true;

    let email = task.user_email.clone();
    let title = task.title.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        println!("Notification sent to {} for completed task: {}", email, title);
    });

    Ok(Json(task.clone()))
}

