use serde::{Serialize, Deserialize};
use axum::{
    extract::{Query, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone)]
struct AppState {
    cache: Arc<Mutex<HashMap<String, CacheEntry>>>,
    client: reqwest::Client,
}

#[derive(Clone)]
struct CacheEntry {
    at: Instant,
    data: WeatherOut,
}


#[derive(Debug, Deserialize)]
struct WeatherQuery {
    city_name: String,
    lat: f64,
    lon: f64,
}

#[derive(Debug, Clone, Serialize)]
struct WeatherOut {
    city_name: String,
    temperature: Option<f64>,
    windspeed: Option<f64>,
    weathercode: Option<i64>,
    time: Option<String>,
    cached: bool,
}

#[derive(Debug, Deserialize)]
struct OpenMeteoResponse {
    current_weather: Option<OpenMeteoCurrent>,
}

#[derive(Debug, Deserialize)]
struct OpenMeteoCurrent {
    temperature: Option<f64>,
    windspeed: Option<f64>,
    weathercode: Option<i64>,
    time: Option<String>,
}

#[tokio::main]
async fn main() {

    let state = AppState {
        cache: Arc::new(Mutex::new(HashMap::new())),
        client: reqwest::Client::new(),
    };

    let app = Router::new()
        .route("/weather", get(get_weather))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000")
        .await
        .unwrap();

    axum::serve(listener, app).await.unwrap();
}

async fn get_weather(State(state): State<AppState>, Query(q): Query<WeatherQuery>) -> Result<Json<WeatherOut>, StatusCode> {
    let key = format!("{:.2},{:.2}", q.lat, q.lon);
    let ttl = Duration::from_secs(15 * 60);

    if let Some(entry) = state.cache.lock().unwrap().get(&key).cloned() {
        if entry.at.elapsed() < ttl {
            let mut out = entry.data.clone();
            out.city_name = q.city_name;
            out.cached = true;
            return Ok(Json(out))
        }
    }

    let url = "https://api.open-meteo.com/v1/forecast";
    let res = state
        .client
        .get(url)
        .query(&[
            ("latitude", q.lat.to_string()),
            ("longitude", q.lon.to_string()),
            ("current_weather", "true".to_string()),
            ("timezone", "auto".to_string()),
        ])
        .send()
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;

    let body:OpenMeteoResponse = res.json().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
    let current = body.current_weather.unwrap_or(OpenMeteoCurrent {
        temperature: None,
        windspeed: None,
        weathercode: None,
        time: None,
    });

    let out = WeatherOut {
        city_name: q.city_name,
        temperature: current.temperature,
        windspeed: current.windspeed,
        weathercode: current.weathercode,
        time: current.time,
        cached: false,
    };

    state.cache.lock().unwrap().insert(
        key,
        CacheEntry {
            at: Instant::now(),
            data: out.clone(),
        },
        );

    Ok(Json(out))
}
