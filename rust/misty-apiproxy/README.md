# Misty API Debug Proxy

An on-demand HTTP proxy for inspecting API requests and responses.

## Run

```sh
cargo run --release
```

Enter the API endpoint, optional authentication header and listen address. The default listen address is `127.0.0.1:40110`.

For a Bearer token, enter `Authorization` as the header name and `Bearer <token>` as its value.

## Usage

```sh
curl -H 'Content-Type: application/json' --data-binary @request.json \
  http://127.0.0.1:40110/
```

POST forwards the body to the configured endpoint and returns the upstream status and response body. The proxy does not parse the payload or follow redirects. It requests uncompressed responses for the monitor. Connection-specific headers are removed; the configured authentication header takes precedence.

GET shows the last completed exchange. Refresh the page to see new results. Bodies are also printed to the terminal and buffered in memory. Non-UTF-8 data is displayed as text with replacement characters, but forwarded unchanged.

The proxy itself has no authentication. Anyone with access can use the configured upstream credentials indirectly and view the last exchange. Keep it on a trusted network and stop it when finished.
