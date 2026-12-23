# Misty Debug Proxy

A small Rust application for inspecting HTTP API requests and responses during on-demand debugging.

## Run

```sh
cargo run --release
```

Enter the upstream URL, authentication method, listen address and debug proxy credentials when prompted. The default listen address is `127.0.0.1:40110`.

Upstream authentication supports Bearer tokens, Basic Auth and custom credential headers. Unauthenticated upstream requests are also supported.

## Usage

Open the listen address in a browser and sign in. The page shows the request and response. You can also send requests directly to the proxy:

| Method | Path | Purpose |
| --- | --- | --- |
| GET | `/` | Debug view |
| POST | `/inspect` | Send a request and inspect the response |
| GET | `/last` | Retrieve the last exchange |

The proxy uses the configured upstream origin and does not follow redirects. It prints each exchange to the terminal. Known credential headers are redacted; request and response bodies may still contain secrets.

Use HTTPS when exposing the proxy over a network. Stop the process with Ctrl+C when finished.
