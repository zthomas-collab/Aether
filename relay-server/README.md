# MuleNet relay

From the repository root, run `docker compose -f relay-server/compose.yaml up --build`. The relay listens at `http://127.0.0.1:3000` by default. Set `MULENET_PORT` to change the published port. Redis 7 stays on the internal Compose network and persists queued ciphertext in the `redis-data` volume. `GET /healthz` returns 204 when Redis is reachable. For an Internet deployment, place the relay behind an HTTPS endpoint.

For native use, run `cargo run --locked -p mulenet-relay` and supply `REDIS_URL` if Redis is unavailable at `redis://127.0.0.1:6379/`. Set `MULENET_BIND` to override the default `0.0.0.0:3000` native listener.

## HTTP API

- `POST /v1/packets` accepts `application/octet-stream` up to 4 MiB. Each frame has a four-byte big-endian length followed by a MuleNet wire packet. Use the core bridge batch function for smallest-packet-first uploads. The relay checks the full batch before storing any frame.
- Successful POST responses return JSON `{"receipts":[{"packet_id":"…","status":"stored"}]}`, in request frame order. Statuses are `stored`, `duplicate`, `expired`, and `conflict`. Confirm local uploads only for `stored` and `duplicate`. A UUID reused with different wire bytes produces `conflict`; a changed hop count still qualifies as a duplicate. A retry after a transport or Redis failure can safely resend the same batch.
- `GET /v1/packets?hint=<8 hexadecimal digits>` returns a length-prefixed binary batch up to 4 MiB and 128 packets. If `X-MuleNet-Next-Cursor` is present, pass its value as `cursor` with the same hint. Start the next poll without a cursor to pick up items that arrived before the previous cursor. Downloads are non-destructive.
- Redis applies each packet’s original `expires_at` as an absolute TTL. Duplicate uploads keep the original deadline. The relay indexes the public recipient hint, packet UUID and expiry. It stores the original wire bytes and has no decryption keys. A hint is a routing filter, so clients authenticate every local delivery end to end. Redis persistence can retain encrypted history until its persistence files are rewritten.

## Integration tests

From the repository root, start an isolated Redis instance and run the tests.

```sh
docker run --rm -d --name mulenet-test-redis -p 127.0.0.1:16379:6379 redis:7.4-alpine
TEST_REDIS_URL=redis://127.0.0.1:16379/ cargo test --locked -p mulenet-relay --test relay -- --ignored
docker stop mulenet-test-redis
```
