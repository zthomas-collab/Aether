use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::{
    body::{to_bytes, Body, Bytes},
    http::{header, Method, Request, StatusCode},
    Router,
};
use mulenet_core::{
    seal_message,
    wire::{decode_batch, encode_batch, MeshPacket, MAX_BATCH_BYTES},
    Identity,
};
use serde_json::Value;
use tower::ServiceExt;

fn now() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        .try_into()
        .unwrap()
}

fn fixture(ttl: u32, data: &[u8]) -> MeshPacket {
    let target = Identity::generate().contact();
    seal_message(&target.exchange_pub, target.hint(), data, ttl, now()).unwrap()
}

async fn setup() -> (Router, redis::aio::MultiplexedConnection) {
    let url =
        std::env::var("TEST_REDIS_URL").expect("Set TEST_REDIS_URL to a Redis 7 test instance");
    let connection = redis::Client::open(url.as_str())
        .unwrap()
        .get_multiplexed_async_connection()
        .await
        .unwrap();
    (mulenet_relay::router(&url).await.unwrap(), connection)
}

async fn post(app: &Router, body: Vec<u8>, media: &str) -> (StatusCode, Bytes) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/packets")
                .header(header::CONTENT_TYPE, media)
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    (
        status,
        to_bytes(response.into_body(), MAX_BATCH_BYTES)
            .await
            .unwrap(),
    )
}

async fn upload(app: &Router, packets: &[MeshPacket]) -> Value {
    let (status, body) = post(
        app,
        encode_batch(packets).unwrap(),
        "application/octet-stream",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    serde_json::from_slice::<Value>(&body).unwrap()["receipts"].clone()
}

async fn get(app: &Router, query: &str) -> axum::response::Response {
    app.clone()
        .oneshot(
            Request::get(format!("/v1/packets?{query}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn packets(response: axum::response::Response) -> Vec<MeshPacket> {
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "application/octet-stream"
    );
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    decode_batch(
        &to_bytes(response.into_body(), MAX_BATCH_BYTES)
            .await
            .unwrap(),
    )
    .unwrap()
}

#[tokio::test]
#[ignore = "requires TEST_REDIS_URL"]
async fn opaque_binary_roundtrip_is_shared_and_hint_scoped() {
    let (app, _) = setup().await;
    let item = fixture(60, b"opaque ciphertext");
    let other_hint = hex::encode(item.recipient_hint.map(|byte| !byte));
    let hint = hex::encode_upper(item.recipient_hint);
    let receipts = upload(&app, std::slice::from_ref(&item)).await;
    assert_eq!(receipts[0]["status"], "stored");
    assert_eq!(receipts[0]["packet_id"], hex::encode(item.packet_id));
    assert!(packets(get(&app, &format!("hint={other_hint}")).await)
        .await
        .is_empty());
    for _ in 0..2 {
        assert_eq!(
            packets(get(&app, &format!("hint={hint}")).await).await,
            vec![item.clone()]
        );
    }
    let health = app
        .oneshot(Request::get("/healthz").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(health.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
#[ignore = "requires TEST_REDIS_URL"]
async fn redis_expiry_is_absolute_and_duplicate_does_not_extend_it() {
    let (app, mut redis) = setup().await;
    let item = fixture(4, b"soon gone");
    let key = format!("mulenet:v1:packet:{}", hex::encode(item.packet_id));
    let index = format!("mulenet:v1:hint:{}", hex::encode(item.recipient_hint));
    assert_eq!(
        upload(&app, std::slice::from_ref(&item)).await[0]["status"],
        "stored"
    );
    let mut forwarded = item.clone();
    forwarded.hop_count += 1;
    assert_eq!(upload(&app, &[forwarded]).await[0]["status"], "duplicate");
    for key in [&key, &index] {
        let expiration: u32 = redis::cmd("EXPIRETIME")
            .arg(key)
            .query_async(&mut redis)
            .await
            .unwrap();
        assert_eq!(expiration, item.expires_at);
    }
    let mut conflicting = item.clone();
    conflicting.ciphertext[0] ^= 1;
    assert_eq!(upload(&app, &[conflicting]).await[0]["status"], "conflict");
    while now() <= item.expires_at {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        packets(get(&app, &format!("hint={}", hex::encode(item.recipient_hint))).await)
            .await
            .is_empty()
    );
    let exists: u8 = redis::cmd("EXISTS")
        .arg(&key)
        .arg(&index)
        .query_async(&mut redis)
        .await
        .unwrap();
    assert_eq!(exists, 0);
    assert_eq!(upload(&app, &[item]).await[0]["status"], "expired");
}

#[tokio::test]
#[ignore = "requires TEST_REDIS_URL"]
async fn rejects_bad_requests_before_writing_a_batch_prefix() {
    let (app, _) = setup().await;
    let item = fixture(60, b"valid prefix");
    let mut frames = encode_batch(std::slice::from_ref(&item)).unwrap();
    frames.extend_from_slice(&[0, 0, 0, 5, 1]);
    assert_eq!(
        post(&app, frames, "application/octet-stream").await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        post(&app, vec![], "application/json").await.0,
        StatusCode::UNSUPPORTED_MEDIA_TYPE
    );
    assert_eq!(
        post(
            &app,
            vec![0; MAX_BATCH_BYTES + 1],
            "application/octet-stream"
        )
        .await
        .0,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    assert_eq!(
        get(&app, "hint=zzzzzzzz").await.status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        get(&app, "hint=00aa00aa&cursor=broken").await.status(),
        StatusCode::BAD_REQUEST
    );
    assert!(
        packets(get(&app, &format!("hint={}", hex::encode(item.recipient_hint))).await)
            .await
            .is_empty()
    );
}

#[tokio::test]
#[ignore = "requires TEST_REDIS_URL"]
async fn paging_crosses_byte_and_packet_bounds_without_dropping_packets() {
    let (app, _) = setup().await;
    let target = Identity::generate().contact();
    let hint = hex::encode(target.hint());
    let now = now();
    let large = vec![0; 64 * 1024];
    let samples: Vec<_> = (0..200)
        .map(|i| {
            let data: &[u8] = if i < 70 { &large } else { b"small" };
            seal_message(
                &target.exchange_pub,
                target.hint(),
                data,
                if i < 70 { 60 } else { 120 },
                now,
            )
            .unwrap()
        })
        .collect();
    for chunk in samples.chunks(32) {
        let receipt = upload(&app, chunk).await;
        assert!(receipt
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["status"] == "stored"));
    }
    let mut cursor = String::new();
    let mut ids = Vec::new();
    let mut pages = 0;
    loop {
        pages += 1;
        assert!(pages <= 5);
        let result = get(&app, &format!("hint={hint}&cursor={cursor}")).await;
        cursor = result
            .headers()
            .get("x-mulenet-next-cursor")
            .map(|value| value.to_str().unwrap().to_owned())
            .unwrap_or_default();
        let page = packets(result).await;
        assert!(!page.is_empty());
        assert!(page.len() <= 128);
        ids.extend(page.into_iter().map(|item| item.packet_id));
        if cursor.is_empty() {
            break;
        }
    }
    assert_eq!(pages, 3);
    ids.sort_unstable();
    let mut expected: Vec<_> = samples.iter().map(|item| item.packet_id).collect();
    expected.sort_unstable();
    assert_eq!(ids, expected);
}
