# MuleNet Rust core

This crate exports Rust APIs and UniFFI bindings for the two mobile clients. Build and generate host bindings from the repository root.

```sh
cargo test --workspace --locked
cargo build --locked -p mulenet-core
cargo run --locked -p mulenet-core --features bindgen --bin mulenet-bindgen -- \
  generate --no-format --library target/debug/libmulenet_core.so --language swift --language kotlin \
  --out-dir target/mulenet-bindings
```

Use the host library suffix on macOS or Windows. The binding generator reads the native library’s metadata. Package the platform-specific native library with each client. Given a local database path and a 32-byte database key, `LocalQueue.open` opens SQLCipher and `identity()` loads the existing identity or generates one atomically. The app must generate and protect the database key with the platform’s Keychain or Keystore. The contact bundle contains the Ed25519 public key, the X25519 public key, and an Ed25519 signature binding the exchange key. Verify the contact bundle through a trusted exchange such as an in-person QR scan.

## Protocol

- The account ID is the first 16 bytes of BLAKE2b-512 over the Ed25519 public key, rendered as 26 Crockford Base32 digits. The four-byte routing hint is the first four of those 16 bytes. The hint is a routing filter.
- The outer header is 83 bytes and the inner header is 14 bytes. All multi-byte wire integers are big-endian. The LZ4 size prefix is little-endian, as required by the LZ4 block codec. Frames carry a big-endian four-byte packet length. Batch order is ascending by packet size. This flushes typical text before image chunks. Very large texts can follow smaller chunks.
- Standalone sealed packets use an ephemeral X25519 key, HKDF-SHA256, and XChaCha20-Poly1305. The AEAD authenticates the outer header with the current hop nibble set to zero. Raw `seal_message` accepts serialized inner bytes. `seal_payload` validates and serializes an inner payload for mobile callers.
- For a conversation, `LocalQueue.initiate` creates and queues a sealed starter. `accept` checks the sealed sender proof against an imported contact. The bootstrap nonce carries eight random bytes and a 16-byte proof bound to both identities and the starter packet. The starter UUID is the local session handle at both ends.
- The responder’s first `send` starts the Double Ratchet. Ratcheted packets use the header’s ephemeral key field for the sending DH key. In the nonce field, bytes 0–3 and 4–7 hold the current and previous send-chain counters and bytes 8–23 are random. Receivers retain at most 256 skipped message keys. The client selects an existing session and calls `receive`, which commits state and delivery together after authentication. Failed authentication leaves the stored state intact.
- Text under 120 UTF-8 bytes is raw. Text from 120 bytes through 64 KiB uses LZ4. JPEG, PNG, GIF and WebP input is decoded with resource limits, oriented, scaled down to a maximum edge of 720 pixels, and re-encoded at WebP quality 50. Re-encoding omits source metadata. Chunk indices start at zero, payloads are up to 2,048 bytes, and ACK bits are least-significant-bit first within each byte. For other photo formats, the platform should supply a supported encoded image.

## Queue integration

- BLE peers exchange inventory IDs. Reserve a transfer against a stable peer ID before sending. The grant travels in the BLE sync envelope alongside the packet. A retry to the same peer reuses the reservation. The receiver confirms after durable ingest and treats matching retransmissions as idempotent. Only pass `direct=true` after identifying the intended recipient. Honest BLE nodes start with six copy rights and conserve them across grants. Bridge delivery has its own deduplication path and carries wire packets only.
- The bridge client calls `bridge_batch` for an upload and `confirm_bridge` only for acknowledged packet IDs. It filters downloads by hint and then uses successful end-to-end authentication to establish delivery. Packet expiry is exclusive. Expired packets are omitted from reads used for routing and are physically pruned by `sweep`.
- The app calls `read` when a user opens a message, and schedules cleanup using `next_burn_at`. Run `sweep` when the app starts or resumes and when a timer comes due. A group starts one timer for all of its chunks. SQLCipher uses secure deletion and a retryable vacuum for expired inbox content. An encrypted tombstone consisting of the image group identifier and its deadline prevents late chunks from restoring burned content. Clear UI copies and exclude the app database from backups if the product requires disappearing content across those surfaces. Physical erasure on flash media is outside SQLite’s guarantees.
- Relay and peer devices can see packet size, routing hints, expiry and hop metadata. A compromised endpoint can retain rendered content.
