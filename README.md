# Aether

Aether contains the MuleNet [shared Rust core](core-rust/README.md), [blind relay](relay-server/README.md), [Android interface preview](android/README.md), and [local admin console](admin-dashboard/README.md).

## Amplify Hosting

The repository includes a build for the aggregate delivery audit dashboard. Connect the Aether repository and its `main` branch in Amplify Hosting and use the repository-root [build specification](amplify.yml). It runs Python 3, requires no package installs, and publishes the four named files under `dist/`. The [custom HTTP headers](customHttp.yml) apply to the static site.

Preview the same artifact locally:

```sh
python3 admin-dashboard/build_static.py
python3 -m http.server 17072 --bind 127.0.0.1 --directory dist
```

The hosted audit page shows recorded benchmarks and pending device checks. Run the [local admin console](admin-dashboard/README.md) for authenticated access and a live relay health check. The hosted build contains neither the local server nor its credentials. The relay and Redis run separately using [their deployment configuration](relay-server/README.md).

## Tests

Run `cargo test --workspace --locked` for the Rust workspace. The [relay integration tests](relay-server/README.md#integration-tests) use isolated Redis. The [delivery audit](docs/delivery-audit.md) records the measurements shown by the dashboard.
