use std::time::Duration;

use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use mulenet_core::wire::{decode_batch, MAX_BATCH_BYTES};
use redis::{aio::ConnectionManager, Script};
use serde::{Deserialize, Serialize};

const BINARY: &str = "application/octet-stream";
const NEXT_CURSOR: &str = "x-mulenet-next-cursor";
const PAGE_PACKETS: usize = 128;
const REDIS_WRITE_CHUNK: usize = 128;
const REDIS_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
struct Relay {
    redis: ConnectionManager,
    ingest: Script,
    fetch: Script,
}

pub async fn router(redis_url: &str) -> redis::RedisResult<Router> {
    let client = redis::Client::open(redis_url)?;
    let relay = Relay {
        redis: ConnectionManager::new(client).await?,
        ingest: Script::new(include_str!("ingest.lua")),
        fetch: Script::new(include_str!("fetch.lua")),
    };
    Ok(Router::new()
        .route("/v1/packets", get(download).post(upload))
        .route("/healthz", get(health))
        .layer(DefaultBodyLimit::max(MAX_BATCH_BYTES))
        .with_state(relay))
}

#[derive(Debug)]
enum ApiError {
    Invalid(&'static str),
    MediaType,
    Store,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, body) = match self {
            Self::Invalid(message) => (StatusCode::BAD_REQUEST, message),
            Self::MediaType => (
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "Expected application/octet-stream",
            ),
            Self::Store => (StatusCode::SERVICE_UNAVAILABLE, "Packet store unavailable"),
        };
        (status, [(header::CACHE_CONTROL, "no-store")], body).into_response()
    }
}

#[derive(Serialize)]
struct Receipt {
    packet_id: String,
    status: String,
}

#[derive(Serialize)]
struct UploadResponse {
    receipts: Vec<Receipt>,
}

async fn upload(
    State(mut relay): State<Relay>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<impl IntoResponse, ApiError> {
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok());
    if !content_type.is_some_and(|value| {
        value
            .split(';')
            .next()
            .is_some_and(|media| media.trim().eq_ignore_ascii_case(BINARY))
    }) {
        return Err(ApiError::MediaType);
    }
    // Decode the full batch before writing anything so a malformed tail cannot commit a prefix.
    let packets = decode_batch(&body).map_err(ApiError::Invalid)?;
    let mut receipts = Vec::with_capacity(packets.len());
    for chunk in packets.chunks(REDIS_WRITE_CHUNK) {
        let mut operation = relay.ingest.prepare_invoke();
        let mut ids = Vec::with_capacity(chunk.len());
        for packet in chunk {
            let id = hex::encode(packet.packet_id);
            operation
                .arg(&id)
                .arg(hex::encode(packet.recipient_hint))
                .arg(packet.expires_at)
                .arg(packet.encode().map_err(ApiError::Invalid)?);
            ids.push(id);
        }
        let statuses: Vec<String> =
            tokio::time::timeout(REDIS_TIMEOUT, operation.invoke_async(&mut relay.redis))
                .await
                .map_err(|_| ApiError::Store)?
                .map_err(|_| ApiError::Store)?;
        if statuses.len() != ids.len() {
            return Err(ApiError::Store);
        }
        receipts.extend(
            ids.into_iter()
                .zip(statuses)
                .map(|(packet_id, status)| Receipt { packet_id, status }),
        );
    }
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(UploadResponse { receipts }),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DownloadQuery {
    hint: String,
    #[serde(default)]
    cursor: String,
}

fn validate_hex(value: &str, width: usize) -> bool {
    value.len() == width && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

async fn download(
    State(mut relay): State<Relay>,
    Query(query): Query<DownloadQuery>,
) -> Result<Response, ApiError> {
    if !validate_hex(&query.hint, 8) {
        return Err(ApiError::Invalid(
            "Hint must contain eight hexadecimal digits",
        ));
    }
    if !query.cursor.is_empty() && !validate_hex(&query.cursor, 40) {
        return Err(ApiError::Invalid("Invalid cursor"));
    }
    let mut operation = relay.fetch.prepare_invoke();
    operation
        .key(format!(
            "mulenet:v1:hint:{}",
            query.hint.to_ascii_lowercase()
        ))
        .arg(query.cursor.to_ascii_lowercase())
        .arg(MAX_BATCH_BYTES)
        .arg(PAGE_PACKETS);
    let (cursor, packets): (String, Vec<Vec<u8>>) =
        tokio::time::timeout(REDIS_TIMEOUT, operation.invoke_async(&mut relay.redis))
            .await
            .map_err(|_| ApiError::Store)?
            .map_err(|_| ApiError::Store)?;
    let mut batch = Vec::new();
    for packet in packets {
        batch.extend((packet.len() as u32).to_be_bytes());
        batch.extend(packet);
    }
    let mut response = (
        [
            (header::CONTENT_TYPE, BINARY),
            (header::CACHE_CONTROL, "no-store"),
        ],
        batch,
    )
        .into_response();
    if !cursor.is_empty() {
        response.headers_mut().insert(
            NEXT_CURSOR,
            HeaderValue::from_str(&cursor).map_err(|_| ApiError::Store)?,
        );
    }
    Ok(response)
}

async fn health(State(mut relay): State<Relay>) -> Result<StatusCode, ApiError> {
    tokio::time::timeout(
        REDIS_TIMEOUT,
        redis::cmd("PING").query_async::<String>(&mut relay.redis),
    )
    .await
    .map_err(|_| ApiError::Store)?
    .map_err(|_| ApiError::Store)?;
    Ok(StatusCode::NO_CONTENT)
}
