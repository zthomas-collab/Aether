#!/usr/bin/env python3
"""Verify and time a MuleNet relay against an isolated local Redis instance."""

import argparse
import http.client
import json
import math
import secrets
import struct
import subprocess
import time
import uuid


def fixture(count, payload_bytes):
    hint = secrets.token_bytes(4)
    expiry = struct.pack(">I", int(time.time()) + 120)
    packets = {}
    for _ in range(count):
        packet_id = uuid.uuid4().bytes
        packets[packet_id.hex()] = (
            b"\x4d\x01" + packet_id + hint + b"\x0f" + expiry
            + secrets.token_bytes(32 + 24 + payload_bytes + 16)
        )
    return hint.hex(), packets


def frame(packets):
    return b"".join(struct.pack(">I", len(packet)) + packet for packet in packets)


def unframe(batch):
    packets = {}
    while batch:
        if len(batch) < 4:
            raise ValueError("Truncated length prefix")
        length, = struct.unpack(">I", batch[:4])
        if length < 99 or length + 4 > len(batch):
            raise ValueError("Invalid packet length")
        packet, batch = batch[4:4 + length], batch[4 + length:]
        packet_id = packet[2:18].hex()
        if packet_id in packets:
            raise ValueError("Duplicate packet in download")
        packets[packet_id] = packet
    return packets


def request(connection, method, path, body=None):
    headers = {"Content-Type": "application/octet-stream"} if body is not None else {}
    start = time.perf_counter()
    connection.request(method, path, body, headers)
    response = connection.getresponse()
    data = response.read()
    elapsed = time.perf_counter() - start
    if response.status != 200:
        raise RuntimeError(f"{method} returned HTTP {response.status}")
    return elapsed, data


def redis_stats(container, port):
    output = subprocess.check_output(
        ["docker", "exec", container, "redis-cli", "-p", str(port), "INFO", "commandstats"],
        text=True,
    )
    for line in output.splitlines():
        if line.startswith("cmdstat_evalsha:"):
            data = dict(item.split("=", 1) for item in line.split(":", 1)[1].split(","))
            return int(data["calls"]), int(data["usec"])
    return 0, 0


def summarize(samples, transferred_bytes, before, after):
    samples.sort()
    calls = after[0] - before[0]
    return {
        "http_p50_ms": round(samples[math.ceil(len(samples) * 0.50) - 1] * 1000, 3),
        "http_p95_ms": round(samples[math.ceil(len(samples) * 0.95) - 1] * 1000, 3),
        "batch_mib_per_second": round(transferred_bytes / sum(samples) / 1024**2, 2),
        "redis_evalsha_calls": calls,
        "redis_mean_script_ms": round((after[1] - before[1]) / calls / 1000, 3) if calls else None,
    }


def store(connection, packets, expected="stored"):
    elapsed, body = request(connection, "POST", "/v1/packets", frame(packets.values()))
    receipts = json.loads(body)["receipts"]
    if len(receipts) != len(packets) or {
        receipt["packet_id"]: receipt["status"] for receipt in receipts
    } != dict.fromkeys(packets, expected):
        raise RuntimeError("Upload receipts did not match the synthetic batch")
    return elapsed


def fetch(connection, hint, packets):
    elapsed, body = request(connection, "GET", f"/v1/packets?hint={hint}")
    if unframe(body) != packets:
        raise RuntimeError("Downloaded packets differ from the synthetic batch")
    return elapsed


def run(connection, args, count, payload_bytes):
    warm_hint, warm_packets = fixture(count, payload_bytes)
    store(connection, warm_packets)
    store(connection, warm_packets, "duplicate")
    fetch(connection, warm_hint, warm_packets)

    samples = [fixture(count, payload_bytes) for _ in range(args.trials)]
    size = sum(len(packet) + 4 for packet in warm_packets.values()) * len(samples)
    before = redis_stats(args.redis_container, args.redis_port)
    uploads = [store(connection, packets) for _, packets in samples]
    after_upload = redis_stats(args.redis_container, args.redis_port)
    downloads = [fetch(connection, hint, packets) for hint, packets in samples]
    after_download = redis_stats(args.redis_container, args.redis_port)
    return {
        "trials": args.trials,
        "packets_per_batch": count,
        "synthetic_payload_bytes_per_packet": payload_bytes,
        "upload": summarize(uploads, size, before, after_upload),
        "download": summarize(downloads, size, after_upload, after_download),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--relay-port", type=int, default=13001)
    parser.add_argument("--redis-container", default="mulenet-audit-redis")
    parser.add_argument("--redis-port", type=int, default=16389)
    parser.add_argument("--trials", type=int, choices=range(1, 201), metavar="1..200", default=80)
    args = parser.parse_args()

    connection = http.client.HTTPConnection("127.0.0.1", args.relay_port, timeout=10)
    try:
        result = {
            "text_sized": run(connection, args, 1, 128),
            "image_sized": run(connection, args, 64, 2048),
        }
    finally:
        connection.close()
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
