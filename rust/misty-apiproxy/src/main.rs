use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::get,
    Router,
};
use reqwest::{Client, Url};
use std::{
    io::{self, Write},
    net::SocketAddr,
    sync::{Arc, Mutex},
};

struct Exchange {
    request: Bytes,
    status: StatusCode,
    response: Bytes,
}

struct AppState {
    upstream: Url,
    auth: Option<(HeaderName, HeaderValue)>,
    client: Client,
    last: Mutex<Option<Exchange>>,
}

fn prompt(label: &str) -> io::Result<String> {
    print!("{label}: ");
    io::stdout().flush()?;
    let mut line = String::new();
    if io::stdin().read_line(&mut line)? == 0 {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "Input closed"));
    }
    Ok(line.trim_end_matches(['\n', '\r']).to_owned())
}

// Connection-specific headers must not cross an HTTP proxy.
fn forward_headers(mut headers: HeaderMap) -> HeaderMap {
    let connection_headers: Vec<HeaderName> = headers
        .get_all(header::CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .filter_map(|name| HeaderName::from_bytes(name.trim().as_bytes()).ok())
        .collect();
    for name in connection_headers {
        headers.remove(name);
    }
    for name in [
        "connection", "keep-alive", "proxy-connection", "proxy-authenticate",
        "proxy-authorization", "te", "trailer", "transfer-encoding", "upgrade",
        "host", "content-length",
    ] {
        headers.remove(name);
    }
    headers
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn display_body(bytes: &[u8]) -> String {
    serde_json::from_slice::<serde_json::Value>(bytes)
        .and_then(|value| serde_json::to_string_pretty(&value))
        .unwrap_or_else(|_| String::from_utf8_lossy(bytes).into_owned())
}

async fn index(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let content = match state.last.lock().unwrap().as_ref() {
        Some(exchange) => format!(
            "<h2>Request:</h2><blockquote>{}</blockquote>\
             <h2>Response:</h2><blockquote>HTTP {}\n\n{}</blockquote>",
            html_escape(&display_body(&exchange.request)),
            exchange.status,
            html_escape(&display_body(&exchange.response)),
        ),
        None => format!(
            "<pre>{}</pre>",
            html_escape(include_str!("../README.md")),
        ),
    };
    (
        [(header::CACHE_CONTROL, "no-store")],
        Html(
            include_str!("index.html")
                .replace("{{ENDPOINT}}", &html_escape(state.upstream.as_str()))
                .replace("{{CONTENT}}", &content),
        ),
    )
}

async fn relay(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let mut headers = forward_headers(headers);
    headers.insert(header::ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    if let Some((name, value)) = &state.auth {
        headers.insert(name.clone(), value.clone());
    }

    let result = async {
        let response = state.client.post(state.upstream.clone())
            .headers(headers)
            .body(body.clone())
            .send()
            .await?;
        let status = response.status();
        let headers = forward_headers(response.headers().clone());
        let bytes = response.bytes().await?;
        Ok::<_, reqwest::Error>((status, headers, bytes))
    }.await;

    let (status, headers, response) = match result {
        Ok(exchange) => exchange,
        Err(error) => {
            let mut headers = HeaderMap::new();
            headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
            (
                StatusCode::BAD_GATEWAY,
                headers,
                Bytes::from(error.without_url().to_string()),
            )
        }
    };

    println!(
        "Request:\n{}\n\nResponse (HTTP {}):\n{}",
        display_body(&body),
        status,
        display_body(&response),
    );
    *state.last.lock().unwrap() = Some(Exchange {
        request: body,
        status,
        response: response.clone(),
    });

    (status, headers, response).into_response()
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let upstream = Url::parse(&prompt("API endpoint")?)?;
    let name = prompt("Upstream authentication header (blank = none)")?;
    let auth = if name.is_empty() {
        None
    } else {
        let name = HeaderName::from_bytes(name.as_bytes())?;
        let mut value = HeaderValue::from_str(&rpassword::prompt_password("Header value: ")?)?;
        value.set_sensitive(true);
        Some((name, value))
    };
    let listen = prompt("Listen address [127.0.0.1:40110]")?;
    let listen: SocketAddr = if listen.is_empty() {
        "127.0.0.1:40110".parse()?
    } else {
        listen.parse()?
    };

    let state = Arc::new(AppState {
        upstream,
        auth,
        client: Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()?,
        last: Mutex::new(None),
    });

    let app = Router::new()
        .route("/", get(index).post(relay))
        .layer(DefaultBodyLimit::disable())
        .with_state(state);
    let listener = tokio::net::TcpListener::bind(listen).await?;
    println!("Listening on {listen}");
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_hop_by_hop_headers() {
        let mut headers = HeaderMap::new();
        headers.insert(header::CONNECTION, HeaderValue::from_static("x-hop"));
        headers.insert("x-hop", HeaderValue::from_static("discard"));
        headers.insert(header::HOST, HeaderValue::from_static("proxy.example"));
        headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
        let headers = forward_headers(headers);
        assert_eq!(headers.len(), 1);
        assert_eq!(headers[header::CONTENT_TYPE], "application/json");
    }

    #[test]
    fn escapes_html_in_monitor() {
        assert_eq!(html_escape("<script>&</script>"), "&lt;script&gt;&amp;&lt;/script&gt;");
    }
}
