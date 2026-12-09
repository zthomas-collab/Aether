# Aether

Aether contains the MuleNet [shared Rust core](core-rust/README.md), [blind relay](relay-server/README.md), [Android interface preview](android/README.md), and [local admin console](admin-dashboard/README.md).

## Amplify Hosting

The repository includes an [Amplify Gen 3 configuration](amplify.jsonc) for the aggregate delivery audit dashboard. It builds the frontend with Python 3 and publishes only `dist/`. The preview requires AWS CLI v2 with `amplifygen3`, Node.js 24 or later, and an authenticated AWS profile with Amplify permissions.

```sh
aws amplifygen3 help
aws sts get-caller-identity
aws amplifygen3 create --name aether
aws amplifygen3 deploy
```

Run `create` only when the target AWS account and region do not already have the intended Aether app. Sign in using `aws login` or `aws sso login` if the identity check fails. To use the AWS Amplify agent skill, run `aws agent-toolkit add-skill --skill-name aws-amplify` and restart the compatible agent. The default deployment target is `preview`.

The repository also supports Git-connected Amplify Hosting with the root [build specification](amplify.yml) and [custom HTTP headers](customHttp.yml).

Preview the same artifact locally:

```sh
python3 admin-dashboard/build_static.py
python3 -m http.server 17072 --bind 127.0.0.1 --directory dist
```

The hosted audit page shows recorded benchmarks and pending device checks. Run the [local admin console](admin-dashboard/README.md) for authenticated access and a live relay health check. The hosted build contains neither the local server nor its credentials. The relay and Redis run separately using [their deployment configuration](relay-server/README.md).

## Tests

Run `cargo test --workspace --locked` for the Rust workspace. The [relay integration tests](relay-server/README.md#integration-tests) use isolated Redis. The [delivery audit](docs/delivery-audit.md) records the measurements shown by the dashboard.
