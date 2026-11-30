use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::http::header::{self, HeaderValue};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Deserialize, Serialize, Clone)]
struct TermEntry {
    kommunenummer: u16,
    #[serde(rename = "adresseTekst")]
    adressetekst: String,
}

#[derive(Deserialize)]
struct SearchInfo {
    prefix: String,
    kommunenummer: u16,
}

fn load_csv_data(file_path: &str) -> Result<HashMap<u16, Vec<String>>, Box<dyn std::error::Error>> {
    let file = std::fs::File::open(file_path)?;
    let gz_reader = flate2::read::GzDecoder::new(file);
    let mut rdr = csv::ReaderBuilder::new().from_reader(gz_reader);
    let mut data: HashMap<u16, Vec<String>> = HashMap::new();
    for result in rdr.deserialize() {
        let record: TermEntry = result?;
        data.entry(record.kommunenummer)
            .or_default()
            .push(record.adressetekst);
    }
    Ok(data)
}

fn autocomplete<'a>(
    prefix: &str,
    kommunenummer: u16,
    data: &'a HashMap<u16, Vec<String>>,
) -> Option<Vec<&'a String>> {
    let terms = data.get(&kommunenummer)?;
    Some(
        terms
            .iter()
            .filter(|term| term.to_lowercase().starts_with(prefix))
            .take(10)
            .collect(),
    )
}

async fn autocomplete_route(
    Query(search_info): Query<SearchInfo>,
    State(data): State<Arc<HashMap<u16, Vec<String>>>>,
) -> Response {
    let start = std::time::Instant::now();

    let prefix = search_info.prefix.to_lowercase();
    let kommunenummer = search_info.kommunenummer.to_owned();
    let Some(results) = autocomplete(&prefix, kommunenummer, &data) else {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "message": "Invalid kommunenummer",
            })),
        )
            .into_response();
    };

    let mut response = Json(results).into_response();
    let headers = response.headers_mut();
    headers.append(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    headers.append(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET"),
    );
    headers.append(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("accept"),
    );
    headers.append(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static("Content-Type,Content-Length,Content-Range"),
    );

    println!("Search took: {:?}", start.elapsed());

    response
}

async fn health_route() -> impl IntoResponse {
    Json(json!({ "status": "ok" }))
}

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() -> std::io::Result<()> {
    // Print process ID
    println!("Process ID: {}", std::process::id());

    let start = std::time::Instant::now();
    println!("Loading data...");
    let data =
        Arc::new(load_csv_data("data/adresser.filtered.csv.gz").expect("Failed to load CSV data"));
    println!("Data loaded in: {:?}", start.elapsed());

    let port = std::env::var("PORT").unwrap_or("8080".to_string());

    let app = Router::new()
        .route("/autocomplete", get(autocomplete_route))
        .route("/health", get(health_route))
        .with_state(data);

    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{}", port)).await?;
    axum::serve(listener, app).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_smoke_test_load_csv_data() {
        let data = load_csv_data("data/adresser.sample.csv.gz").expect("Failed to load CSV data");
        assert!(!data.is_empty());
    }

    #[test]
    fn test_autocomplete() {
        let data = helpers::dummy_hashmap();
        let results =
            autocomplete("test", 1234, &data).expect("Failed to get autocomplete results");
        assert_eq!(results.len(), 2);
        assert_eq!(results[0], "Testveien 1");
    }

    #[test]
    fn test_autocomplete_no_results() {
        let data = helpers::dummy_hashmap();
        let results = autocomplete("foo", 1234, &data);
        assert!(results.is_some());
        assert_eq!(results.unwrap().len(), 0);
    }

    #[test]
    fn test_autocomplete_invalid_kommunenummer() {
        let data = helpers::dummy_hashmap();
        let results = autocomplete("test", 9999, &data);
        assert!(results.is_none());
    }

    mod helpers {
        use std::collections::HashMap;

        pub fn dummy_hashmap() -> HashMap<u16, Vec<String>> {
            let mut data: HashMap<u16, Vec<String>> = HashMap::new();
            data.insert(
                1234,
                vec!["Testveien 1".to_string(), "Testveien 2".to_string()],
            );
            data
        }
    }
}
