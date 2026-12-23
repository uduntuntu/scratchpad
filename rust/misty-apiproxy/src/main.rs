use axum::{
    extract::{DefaultBodyLimit, Request, State},
    http::{header, HeaderMap, HeaderName, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::{Client, Url};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{io::{self, Write}, net::SocketAddr, sync::Arc, time::Duration};
use subtle::ConstantTimeEq;
use tokio::sync::{RwLock, Semaphore};

const MAX_REQUEST: usize = 2 * 1024 * 1024;
const MAX_RESPONSE: usize = 4 * 1024 * 1024;

struct AppState {
    upstream: Url,
    upstream_auth: Option<(HeaderName, HeaderValue)>,
    debug_auth: Vec<u8>,
    client: Client,
    last: RwLock<Option<Value>>,
    slots: Semaphore,
}

#[derive(Deserialize)]
struct HeaderField {
    name: String,
    value: String,
}

#[derive(Deserialize)]
struct InspectRequest {
    method: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    headers: Vec<HeaderField>,
    body: Option<String>,
    body_base64: Option<String>,
}

type ErrorResponse = (StatusCode, Json<Value>);

fn error(status: StatusCode, message: impl Into<String>) -> ErrorResponse {
    (status, Json(json!({"error": message.into()})))
}

fn prompt(label: &str, default: Option<&str>) -> io::Result<String> {
    if let Some(value) = default { print!("{label} [{value}]: "); }
    else { print!("{label}: "); }
    io::stdout().flush()?;
    let mut line = String::new();
    if io::stdin().read_line(&mut line)? == 0 {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "Input closed"));
    }
    let result = line.trim_end_matches(['\n', '\r']);
    Ok(if result.is_empty() { default.unwrap_or("").to_owned() } else { result.to_owned() })
}

fn secret(label: &str) -> io::Result<String> {
    let value = rpassword::prompt_password(format!("{label}: "))?;
    if value.is_empty() {
        Err(io::Error::new(io::ErrorKind::InvalidInput, "Credential cannot be empty"))
    } else { Ok(value) }
}

fn valid_target(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https") && url.host_str().is_some()
        && url.username().is_empty() && url.password().is_none() && url.fragment().is_none()
}

fn resolve_target(base: &Url, path: &str) -> Result<Url, &'static str> {
    let target = if path.is_empty() { base.clone() } else {
        // Accept relative paths/queries and same-origin absolute paths only.
        base.join(path).map_err(|_| "Invalid relative path")?
    };
    if !valid_target(&target) || target.origin() != base.origin() {
        return Err("The target must remain on the configured API origin");
    }
    Ok(target)
}

fn blocked_header(name: &HeaderName) -> bool {
    matches!(name.as_str(), "host" | "content-length" | "connection" | "keep-alive"
        | "proxy-authenticate" | "proxy-authorization" | "te" | "trailer" | "transfer-encoding"
        | "upgrade" | "forwarded" | "x-forwarded-host" | "x-forwarded-proto" | "x-forwarded-for")
}

fn sensitive_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    matches!(name.as_str(), "authorization" | "proxy-authorization" | "cookie" | "set-cookie"
        | "password" | "api_key" | "apikey" | "x-api-key" | "key" | "signature")
        || name.contains("secret") || name.contains("token") || name.contains("api-key")
}

fn visible_url(url: &Url) -> String {
    let mut masked = url.clone();
    if url.query().is_some() {
        let pairs: Vec<_> = url.query_pairs().map(|(key, value)| {
            let val = if sensitive_name(&key) { "[redacted]".to_owned() } else { value.into_owned() };
            (key.into_owned(), val)
        }).collect();
        masked.query_pairs_mut().clear().extend_pairs(pairs);
    }
    masked.to_string()
}

fn header_snapshot(headers: &HeaderMap, auth: Option<&HeaderName>) -> Vec<Value> {
    headers.iter().map(|(name, value)| {
        let display = if value.is_sensitive() || sensitive_name(name.as_str()) || auth == Some(name) {
            "[redacted]".to_owned()
        } else { String::from_utf8_lossy(value.as_bytes()).into_owned() };
        json!({"name": name.as_str(), "value": display})
    }).collect()
}

fn body_snapshot(bytes: &[u8]) -> Value {
    match std::str::from_utf8(bytes) {
        Ok(text) => json!({"encoding": "utf-8", "value": text}),
        Err(_) => json!({"encoding": "base64", "value": STANDARD.encode(bytes)}),
    }
}

fn basic_header(user: &str, password: &str) -> String {
    format!("Basic {}", STANDARD.encode(format!("{user}:{password}")))
}

fn correct_login(headers: &HeaderMap, expected: &[u8]) -> bool {
    headers.get(header::AUTHORIZATION)
        .map(|got| bool::from(got.as_bytes().ct_eq(expected)))
        .unwrap_or(false)
}

async fn login(State(state): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    if correct_login(req.headers(), &state.debug_auth) { return next.run(req).await; }
    let mut response = (StatusCode::UNAUTHORIZED, "Debug proxy authentication required").into_response();
    response.headers_mut().insert(header::WWW_AUTHENTICATE,
        HeaderValue::from_static("Basic realm=\"Misty Debug Proxy\", charset=\"UTF-8\""));
    response
}

async fn no_cache(req: Request, next: Next) -> Response {
    let mut response = next.run(req).await;
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    response.headers_mut().insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    response.headers_mut().insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    response
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
        .replace('"', "&quot;").replace('\'', "&#39;")
}

async fn index(State(state): State<Arc<AppState>>) -> Html<String> {
    Html(include_str!("index.html").replace("{{ENDPOINT}}", &html_escape(&visible_url(&state.upstream))))
}

async fn last(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(state.last.read().await.clone().unwrap_or(Value::Null))
}

async fn inspect(State(state): State<Arc<AppState>>, Json(spec): Json<InspectRequest>)
    -> Result<Json<Value>, ErrorResponse>
{
    let _slot = state.slots.try_acquire().map_err(|_| error(StatusCode::TOO_MANY_REQUESTS, "Another request is running"))?;
    let method = Method::from_bytes(spec.method.as_bytes())
        .map_err(|_| error(StatusCode::BAD_REQUEST, "Invalid HTTP method"))?;
    if method == Method::CONNECT || method == Method::TRACE {
        return Err(error(StatusCode::BAD_REQUEST, "CONNECT and TRACE are not supported"));
    }
    let target = resolve_target(&state.upstream, &spec.path)
        .map_err(|e| error(StatusCode::BAD_REQUEST, e))?;
    let mut headers = HeaderMap::new();
    for input in spec.headers {
        let name = HeaderName::from_bytes(input.name.as_bytes())
            .map_err(|_| error(StatusCode::BAD_REQUEST, "Invalid header name"))?;
        if blocked_header(&name) {
            return Err(error(StatusCode::BAD_REQUEST, format!("Header managed by the proxy: {name}")));
        }
        if state.upstream_auth.as_ref().map(|(n, _)| n == &name).unwrap_or(false) {
            return Err(error(StatusCode::BAD_REQUEST, "Configured authentication header cannot be overridden"));
        }
        let mut value = HeaderValue::from_str(&input.value)
            .map_err(|_| error(StatusCode::BAD_REQUEST, "Invalid header value"))?;
        if sensitive_name(name.as_str()) { value.set_sensitive(true); }
        headers.append(name, value);
    }
    if let Some((name, value)) = &state.upstream_auth { headers.insert(name.clone(), value.clone()); }
    if target.scheme() != "https" && headers.iter().any(|(n, v)| v.is_sensitive() || sensitive_name(n.as_str())) {
        return Err(error(StatusCode::BAD_REQUEST, "Credential-bearing requests require HTTPS"));
    }
    let body = match (spec.body, spec.body_base64) {
        (Some(text), None) => Some(text.into_bytes()),
        (None, Some(encoded)) => Some(STANDARD.decode(encoded)
            .map_err(|_| error(StatusCode::BAD_REQUEST, "Invalid base64 body"))?),
        (None, None) => None,
        _ => return Err(error(StatusCode::BAD_REQUEST, "Use either body or body_base64")),
    };
    let mut builder = state.client.request(method.clone(), target.clone()).headers(headers);
    if let Some(bytes) = &body { builder = builder.body(bytes.clone()); }
    let request = builder.build().map_err(|e| error(StatusCode::BAD_REQUEST, e.without_url().to_string()))?;
    let auth_name = state.upstream_auth.as_ref().map(|(n, _)| n);
    let request_info = json!({
        "method": method.as_str(), "url": visible_url(&target),
        "headers": header_snapshot(request.headers(), auth_name),
        "body": body.as_deref().map(body_snapshot),
    });
    let response_info = match state.client.execute(request).await {
        Ok(mut response) => {
            let status = response.status().as_u16();
            let headers = header_snapshot(response.headers(), auth_name);
            let mut bytes = Vec::new();
            let mut truncated = false;
            let mut read_error = None;
            loop {
                match response.chunk().await {
                    Ok(Some(chunk)) => {
                        let remaining = MAX_RESPONSE - bytes.len();
                        if chunk.len() > remaining {
                            bytes.extend_from_slice(&chunk[..remaining]);
                            truncated = true;
                            break;
                        }
                        bytes.extend_from_slice(&chunk);
                    }
                    Ok(None) => break,
                    Err(e) => { read_error = Some(e.without_url().to_string()); break; }
                }
            }
            json!({"status": status, "headers": headers, "body": body_snapshot(&bytes),
                "truncated": truncated, "read_error": read_error})
        }
        Err(e) => json!({"error": e.without_url().to_string()}),
    };
    let exchange = json!({"request": request_info, "response": response_info});
    // Bodies are intentionally visible for debugging. Do not send sensitive payloads
    // unless you are comfortable with their display in the browser and terminal.
    println!("{}", serde_json::to_string_pretty(&exchange).unwrap_or_default());
    *state.last.write().await = Some(exchange.clone());
    Ok(Json(exchange))
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("Misty Debug Proxy (on-demand; credentials kept in memory)");
    let upstream = Url::parse(&prompt("API endpoint", None)?)?;
    if !valid_target(&upstream) { return Err(invalid("Enter an HTTP(S) URL without embedded credentials or fragment").into()); }
    let scheme = prompt("Upstream authentication: none / bearer / basic / header", Some("none"))?;
    let upstream_auth = match scheme.to_ascii_lowercase().as_str() {
        "none" => None,
        "bearer" => {
            let token = match std::env::var("MISTY_UPSTREAM_TOKEN") {
                Ok(value) if !value.is_empty() => { println!("Using MISTY_UPSTREAM_TOKEN"); value }
                _ => secret("Bearer token")?,
            };
            Some((header::AUTHORIZATION, HeaderValue::from_str(&format!("Bearer {token}"))?))
        }
        "basic" => {
            let user = prompt("Upstream username", None)?;
            if user.contains(':') { return Err(invalid("Username cannot contain a colon").into()); }
            Some((header::AUTHORIZATION, HeaderValue::from_str(&basic_header(&user, &secret("Upstream password")?))?))
        }
        "header" => {
            let name = HeaderName::from_bytes(prompt("Credential header name", None)?.as_bytes())?;
            if blocked_header(&name) { return Err(invalid("Unsupported credential header name").into()); }
            Some((name, HeaderValue::from_str(&secret("Credential header value")?)?))
        }
        _ => return Err(invalid("Unknown authentication mode").into()),
    }.map(|(name, mut value)| { value.set_sensitive(true); (name, value) });
    if upstream_auth.is_some() && upstream.scheme() != "https" {
        return Err(invalid("Upstream credentials require an HTTPS endpoint").into());
    }
    let listen: SocketAddr = prompt("Listen address", Some("127.0.0.1:40110"))?.parse()?;
    let debug_user = prompt("Debug proxy username", Some("monitor"))?;
    if debug_user.contains(':') || debug_user.is_empty() { return Err(invalid("Invalid debug username").into()); }
    let debug_password = secret("Debug proxy password (at least 12 characters)")?;
    if debug_password.len() < 12 { return Err(invalid("Debug password must be at least 12 characters").into()); }
    let debug_auth = basic_header(&debug_user, &debug_password).into_bytes();
    let client = Client::builder().connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none()).build()?;
    let state = Arc::new(AppState { upstream, upstream_auth, debug_auth, client,
        last: RwLock::new(None), slots: Semaphore::new(1) });
    let app = Router::new().route("/", get(index)).route("/last", get(last))
        .route("/inspect", post(inspect))
        .layer(DefaultBodyLimit::max(MAX_REQUEST))
        .layer(middleware::from_fn_with_state(state.clone(), login))
        .layer(middleware::from_fn(no_cache))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind(listen).await?;
    println!("Listening on {listen}. Stop with Ctrl+C. Request and response bodies are printed to the terminal.");
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_origin_only() {
        let base = Url::parse("https://example.test/api/v2/client").unwrap();
        assert_eq!(resolve_target(&base, "").unwrap(), base);
        assert_eq!(resolve_target(&base, "/v3/items?q=1").unwrap().as_str(), "https://example.test/v3/items?q=1");
        assert!(resolve_target(&base, "//other.test/private").is_err());
        assert!(resolve_target(&base, "http://example.test/api").is_err());
        assert!(resolve_target(&base, "https://user:pass@example.test/api").is_err());
    }

    #[test]
    fn header_redaction() {
        let mut headers = HeaderMap::new();
        headers.insert(header::AUTHORIZATION, HeaderValue::from_static("Bearer secret"));
        headers.insert("x-example-secret", HeaderValue::from_static("secret"));
        let result = serde_json::to_string(&header_snapshot(&headers, None)).unwrap();
        assert!(!result.contains("Bearer secret"));
        assert!(result.contains("[redacted]"));
    }

    #[test]
    fn debug_login() {
        let expected = basic_header("monitor", "long-password");
        let mut headers = HeaderMap::new();
        assert!(!correct_login(&headers, expected.as_bytes()));
        headers.insert(header::AUTHORIZATION, HeaderValue::from_str(&expected).unwrap());
        assert!(correct_login(&headers, expected.as_bytes()));
    }

    #[test]
    fn query_redaction() {
        let url = Url::parse("https://example.test/demo?api_key=hide&other=visible").unwrap();
        let output = visible_url(&url);
        assert!(!output.contains("hide"));
        assert!(output.contains("other=visible"));
    }
}
