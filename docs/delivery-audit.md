# MuleNet delivery audit

The Android app currently uses in-memory demo data. Its manifest registers the activity without Bluetooth permissions or a connected-device service. The app does not scan, advertise, open GATT or L2CAP channels, or upload through the relay. Android discovery, radio throughput, battery cost, and end-to-end queue wait require a real transport and physical phones.

## Queue and relay results

The Rust bridge queue orders unexpired, unacknowledged packets by encoded wire length, then packet UUID. This prioritizes typical short text over image chunks. A long text packet can follow shorter chunks, and opaque relay traffic carries no visible content type. A partial SQLite index now supports this order for pending uploads. Existing databases create the index on open. This speeds batch selection and adds index maintenance on writes.

A 25-run in-memory SQLite comparison used 12,000 synthetic queue rows with mixed sizes, expired entries, and uploaded entries. The same query selected 4,192,740 bytes before and after indexing. Median batch selection was **32.812 ms → 1.400 ms**. The query plan replaced a full scan and temporary sort with an index scan. This measures selection in the local SQLite harness. It does not measure phone storage, SQLCipher overhead, or time waiting for a connection.

An isolated Redis 7.4 instance and the relay container ran on the same cloud host. There were 80 sequential requests per operation and workload after warmup. The benchmark checked upload receipts, duplicate behavior, and exact bytes on download.

| Workload | HTTP upload p50 / p95 | Redis ingest mean | HTTP download p50 / p95 | Redis fetch mean |
| --- | ---: | ---: | ---: | ---: |
| 1 frame with a 128-byte synthetic payload | 0.289 / 0.950 ms | 0.036 ms | 0.202 / 0.658 ms | 0.051 ms |
| 64 frames with 2,048-byte synthetic payloads | 1.684 / 3.055 ms | 1.401 ms | 0.754 / 1.233 ms | 0.430 ms |

HTTP timings include request and response I/O over loopback. Redis uses the change in `INFO commandstats` for `EVALSHA`, which measures server-side script execution and excludes network I/O. Redis means and HTTP percentiles describe different statistics. Run the script against a quiet, disposable stack because other commands using Lua can contaminate the counters. The benchmark sends synthetic bytes and prints aggregate results without account identifiers or payloads.

With [the Compose stack](../relay-server/README.md) running locally in isolation, execute from the repository root:

```sh
python3 relay-server/tools/benchmark.py --relay-port 3000 \
  --redis-container "$(docker compose -f relay-server/compose.yaml ps -q redis)" \
  --redis-port 6379
```

## Device acceptance tests

| Path | Test | Record |
| --- | --- | --- |
| Discovery | Two phones at fixed distances, then repeat in background and screen-off conditions. Compare scan and advertise settings against the default configuration. | Discovery success, time to first sighting, RSSI distribution, battery cost |
| Image transfer | Transfer identical images over GATT and L2CAP CoC where supported. Disconnect halfway, reconnect, and check that the receiver reconstructs identical bytes. | Actual PHY and MTU, acknowledged payload bytes per second, retransmitted chunks, fallback reason |
| Text latency | Queue a short text during an image transfer. Exercise a warm connection and a fresh connection. Verify the next eligible short packet gets service before remaining image work. | Time to first text, queue wait, connection setup, transaction and ACK time |
| Mesh and bridge | Use a third phone to carry a packet between out-of-range phones. Repeat with and without a relay path. | Per-hop queue wait, radio transfer duration, HTTP duration, Redis script duration, eventual authenticated receipt |

For each device, use a monotonic clock for local stage durations. Use synchronized clocks with recorded error bounds for one-way timings across phones, or record round-trip timing. Keep device diagnostics to timing, sizes, protocol counters, and error classes.
