use std::{fmt::Write, path::Path, time::Duration};

use bincode::Options;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use zeroize::Zeroizing;

use crate::{
    crypto::Identity,
    ratchet::Session,
    wire::{InnerPayload, MeshPacket, MAX_BATCH_BYTES},
};

pub const INITIAL_COPIES: u8 = 6;

#[derive(Debug, thiserror::Error)]
pub enum QueueError {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("Queue database error: {0}")]
    Database(#[from] rusqlite::Error),
}

impl From<&'static str> for QueueError {
    fn from(value: &'static str) -> Self {
        Self::Invalid(value)
    }
}

pub struct Queue(Connection);

#[derive(Clone, Debug, uniffi::Record)]
pub struct Transfer {
    pub packet: Vec<u8>,
    pub copies: u8,
}

impl Queue {
    pub fn open(path: impl AsRef<Path>, key: &[u8; 32]) -> Result<Self, QueueError> {
        let db = Connection::open(path)?;
        let mut key_hex = Zeroizing::new(String::with_capacity(67));
        key_hex.push_str("x'");
        for byte in key {
            write!(&mut *key_hex, "{byte:02x}").unwrap();
        }
        key_hex.push('\'');
        db.pragma_update(None, "key", key_hex.as_str())?;
        let _: String = db.query_row("PRAGMA cipher_version", [], |row| row.get(0))?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch(
            "
            PRAGMA secure_delete=ON;
            PRAGMA journal_mode=DELETE;
            PRAGMA foreign_keys=ON;
            PRAGMA temp_store=MEMORY;
            CREATE TABLE IF NOT EXISTS identity (
                id INTEGER PRIMARY KEY CHECK(id=1), secret BLOB NOT NULL
            );
            CREATE TABLE IF NOT EXISTS sessions (
                id BLOB PRIMARY KEY, state BLOB NOT NULL
            );
            CREATE TABLE IF NOT EXISTS seen (
                id BLOB PRIMARY KEY, expires INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS packets (
                id BLOB PRIMARY KEY REFERENCES seen(id) ON DELETE CASCADE,
                hint BLOB NOT NULL, expires INTEGER NOT NULL, packet BLOB NOT NULL,
                copies INTEGER NOT NULL CHECK(copies BETWEEN 0 AND 6),
                uploaded INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS transfers (
                id BLOB NOT NULL REFERENCES packets(id) ON DELETE CASCADE,
                peer BLOB NOT NULL, packet BLOB NOT NULL, copies INTEGER NOT NULL,
                direct INTEGER NOT NULL, confirmed INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY(id, peer)
            );
            CREATE TABLE IF NOT EXISTS inbox (
                id BLOB PRIMARY KEY,
                payload BLOB NOT NULL, burn_seconds INTEGER NOT NULL,
                group_id BLOB, burn_at INTEGER
            );
            CREATE TABLE IF NOT EXISTS read_groups (
                group_id BLOB PRIMARY KEY, burn_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS vacuum_pending (generation INTEGER PRIMARY KEY AUTOINCREMENT);
            CREATE INDEX IF NOT EXISTS seen_expiry ON seen(expires);
            CREATE INDEX IF NOT EXISTS packet_hint ON packets(hint, expires);
            CREATE INDEX IF NOT EXISTS packet_bridge_priority
                ON packets(length(packet), id) WHERE uploaded=0;
            CREATE INDEX IF NOT EXISTS inbox_burn ON inbox(burn_at);
            CREATE INDEX IF NOT EXISTS inbox_group ON inbox(group_id);
        ",
        )?;
        Ok(Self(db))
    }

    pub fn identity(&mut self) -> Result<Identity, QueueError> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing = tx
            .query_row("SELECT secret FROM identity WHERE id=1", [], |row| {
                row.get::<_, Vec<u8>>(0).map(Zeroizing::new)
            })
            .optional()?;
        let identity = if let Some(bytes) = existing {
            Identity::from_secret_bytes(&bytes)?
        } else {
            let identity = Identity::generate();
            tx.execute(
                "INSERT INTO identity VALUES (1, ?1)",
                [&identity.secret_bytes()[..]],
            )?;
            identity
        };
        tx.commit()?;
        Ok(identity)
    }

    pub fn enqueue_origin(&mut self, packet: &MeshPacket, now: u32) -> Result<bool, QueueError> {
        if packet.hop_count != 0 {
            return Err(QueueError::Invalid("Local packets must start at hop zero"));
        }
        self.ingest(packet, INITIAL_COPIES, now)
    }

    pub fn ingest(
        &mut self,
        packet: &MeshPacket,
        copies: u8,
        now: u32,
    ) -> Result<bool, QueueError> {
        if packet.expired(now) {
            return Ok(false);
        }
        if !(1..=INITIAL_COPIES).contains(&copies) {
            return Err(QueueError::Invalid("Invalid routing copy count"));
        }
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let inserted = Self::insert_packet(&tx, packet, copies)?;
        tx.commit()?;
        Ok(inserted)
    }

    fn insert_packet(db: &Connection, packet: &MeshPacket, copies: u8) -> Result<bool, QueueError> {
        let bytes = packet.encode()?;
        let inserted = db.execute(
            "INSERT OR IGNORE INTO seen VALUES (?1, ?2)",
            params![packet.packet_id, packet.expires_at],
        )? == 1;
        if inserted {
            db.execute("INSERT INTO packets(id, hint, expires, packet, copies) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![packet.packet_id, packet.recipient_hint, packet.expires_at, bytes, copies])?;
        }
        Ok(inserted)
    }

    fn encode_session(session: &Session) -> Result<Zeroizing<Vec<u8>>, QueueError> {
        bincode::options()
            .with_limit(32 * 1024)
            .serialize(session)
            .map(Zeroizing::new)
            .map_err(|_| QueueError::Invalid("Session serialization failed"))
    }

    fn load_session(db: &Connection, id: &[u8; 16]) -> Result<Session, QueueError> {
        let state: Zeroizing<Vec<u8>> = db
            .query_row("SELECT state FROM sessions WHERE id=?1", [id], |row| {
                row.get(0).map(Zeroizing::new)
            })
            .optional()?
            .ok_or("Unknown session")?;
        bincode::options()
            .with_limit(32 * 1024)
            .deserialize(&state)
            .map_err(|_| QueueError::Invalid("Invalid session state"))
    }

    /// The initial packet UUID is the session handle on both endpoints.
    pub fn initiate(
        &mut self,
        identity: &Identity,
        peer: &[u8],
        payload: &InnerPayload,
        ttl: u32,
        now: u32,
    ) -> Result<[u8; 16], QueueError> {
        let (session, packet) = Session::initiate(identity, peer, payload, ttl, now)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let state = Self::encode_session(&session)?;
        tx.execute(
            "INSERT INTO sessions VALUES (?1, ?2)",
            params![packet.packet_id, state.as_slice()],
        )?;
        if !Self::insert_packet(&tx, &packet, INITIAL_COPIES)? {
            return Err("Duplicate outbound packet".into());
        }
        tx.commit()?;
        Ok(packet.packet_id)
    }

    pub fn accept(
        &mut self,
        identity: &Identity,
        peer: &[u8],
        packet: &MeshPacket,
        now: u32,
    ) -> Result<bool, QueueError> {
        let (session, payload) = Session::accept(identity, peer, packet, now)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !Self::deliver_in(&tx, packet, &payload, Some(packet.packet_id), now)? {
            return Ok(false);
        }
        let state = Self::encode_session(&session)?;
        tx.execute(
            "INSERT INTO sessions VALUES (?1, ?2)",
            params![packet.packet_id, state.as_slice()],
        )?;
        tx.commit()?;
        Ok(true)
    }

    pub fn send(
        &mut self,
        session: [u8; 16],
        payload: &InnerPayload,
        ttl: u32,
        now: u32,
    ) -> Result<[u8; 16], QueueError> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut state = Self::load_session(&tx, &session)?;
        let packet = state.seal(payload, ttl, now)?;
        if !Self::insert_packet(&tx, &packet, INITIAL_COPIES)? {
            return Err("Duplicate outbound packet".into());
        }
        let state = Self::encode_session(&state)?;
        tx.execute(
            "UPDATE sessions SET state=?2 WHERE id=?1",
            params![session, state.as_slice()],
        )?;
        tx.commit()?;
        Ok(packet.packet_id)
    }

    pub fn receive(
        &mut self,
        session: [u8; 16],
        packet: &MeshPacket,
        now: u32,
    ) -> Result<bool, QueueError> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let already_delivered: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM seen WHERE id=?1 AND id NOT IN (SELECT id FROM packets))",
            [packet.packet_id],
            |row| row.get(0),
        )?;
        if already_delivered {
            return Ok(false);
        }
        let mut state = Self::load_session(&tx, &session)?;
        let payload = state.open(packet, now)?;
        let delivered = Self::deliver_in(&tx, packet, &payload, Some(session), now)?;
        let state = Self::encode_session(&state)?;
        tx.execute(
            "UPDATE sessions SET state=?2 WHERE id=?1",
            params![session, state.as_slice()],
        )?;
        tx.commit()?;
        Ok(delivered)
    }

    pub fn next_burn_at(&self) -> Result<Option<i64>, QueueError> {
        Ok(self
            .0
            .query_row("SELECT min(burn_at) FROM inbox", [], |row| row.get(0))?)
    }

    pub fn inventory(&self, now: u32) -> Result<Vec<Vec<u8>>, QueueError> {
        let mut query = self
            .0
            .prepare("SELECT id FROM seen WHERE expires>?1 ORDER BY id")?;
        let rows = query.query_map([now], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn packet(&self, id: [u8; 16], now: u32) -> Result<Option<Vec<u8>>, QueueError> {
        Ok(self
            .0
            .query_row(
                "SELECT packet FROM packets WHERE id=?1 AND expires>?2",
                params![id, now],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn inbox_ids(&self, now: u32) -> Result<Vec<Vec<u8>>, QueueError> {
        let mut query = self
            .0
            .prepare("SELECT id FROM inbox WHERE burn_at IS NULL OR burn_at>?1 ORDER BY rowid")?;
        let rows = query.query_map([now], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn candidates(&self, hint: [u8; 4], now: u32) -> Result<Vec<Vec<u8>>, QueueError> {
        let mut query = self
            .0
            .prepare("SELECT packet FROM packets WHERE hint=?1 AND expires>?2 ORDER BY id")?;
        let rows = query.query_map(params![hint, now], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Reserve a copy grant before sending. Retry using the same stable peer ID.
    /// A hint alone is insufficient to establish direct delivery.
    pub fn reserve(
        &mut self,
        id: [u8; 16],
        peer: [u8; 16],
        direct: bool,
        now: u32,
    ) -> Result<Option<Transfer>, QueueError> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let row = tx
            .query_row(
                "SELECT packet, copies FROM packets WHERE id=?1 AND expires>?2",
                params![id, now],
                |row| Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, u8>(1)?)),
            )
            .optional()?;
        let Some((bytes, copies)) = row else {
            return Ok(None);
        };
        let existing = tx
            .query_row(
                "SELECT packet, copies, confirmed FROM transfers WHERE id=?1 AND peer=?2",
                params![id, peer],
                |row| {
                    Ok((
                        Transfer {
                            packet: row.get(0)?,
                            copies: row.get(1)?,
                        },
                        row.get::<_, bool>(2)?,
                    ))
                },
            )
            .optional()?;
        if let Some((transfer, confirmed)) = existing {
            return Ok((!confirmed).then_some(transfer));
        }
        let mut packet = MeshPacket::decode(&bytes)?;
        if packet.hop_count >= packet.max_hops || copies == 0 || (!direct && copies == 1) {
            return Ok(None);
        }
        let grant = if direct { 1 } else { copies / 2 };
        packet.hop_count += 1;
        let transfer = Transfer {
            packet: packet.encode()?,
            copies: grant,
        };
        tx.execute(
            "UPDATE packets SET copies=copies-?2 WHERE id=?1",
            params![id, grant],
        )?;
        tx.execute(
            "INSERT INTO transfers(id, peer, packet, copies, direct) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, peer, transfer.packet, grant, direct],
        )?;
        tx.commit()?;
        Ok(Some(transfer))
    }

    pub fn confirm(&mut self, id: [u8; 16], peer: [u8; 16]) -> Result<(), QueueError> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let direct: Option<bool> = tx
            .query_row(
                "UPDATE transfers SET confirmed=1 WHERE id=?1 AND peer=?2 RETURNING direct",
                params![id, peer],
                |row| row.get(0),
            )
            .optional()?;
        if direct == Some(true) {
            tx.execute("DELETE FROM packets WHERE id=?1", [id])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn bridge_batch(&self, now: u32) -> Result<Vec<u8>, QueueError> {
        let mut query = self.0.prepare("SELECT packet FROM packets WHERE expires>?1 AND uploaded=0 ORDER BY length(packet), id")?;
        let mut rows = query.query([now])?;
        let mut batch = Vec::new();
        while let Some(row) = rows.next()? {
            let bytes: Vec<u8> = row.get(0)?;
            if batch.len() + 4 + bytes.len() > MAX_BATCH_BYTES {
                break;
            }
            batch.extend((bytes.len() as u32).to_be_bytes());
            batch.extend(bytes);
        }
        Ok(batch)
    }

    pub fn confirm_bridge(&mut self, ids: &[[u8; 16]]) -> Result<(), QueueError> {
        let tx = self.0.transaction()?;
        for id in ids {
            tx.execute("UPDATE packets SET uploaded=1 WHERE id=?1", [id])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Store a validated local delivery while keeping the packet ID for deduplication.
    pub fn deliver(
        &mut self,
        packet: &MeshPacket,
        payload: &InnerPayload,
        now: u32,
    ) -> Result<bool, QueueError> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let delivered = Self::deliver_in(&tx, packet, payload, None, now)?;
        tx.commit()?;
        Ok(delivered)
    }

    fn deliver_in(
        tx: &Connection,
        packet: &MeshPacket,
        payload: &InnerPayload,
        scope: Option<[u8; 16]>,
        now: u32,
    ) -> Result<bool, QueueError> {
        if packet.expired(now) {
            return Ok(false);
        }
        packet.validate()?;
        let bytes = Zeroizing::new(payload.encode()?);
        let group = (payload.content_type == crate::wire::WEBP_CHUNK).then(|| {
            let mut group = scope.map_or_else(Vec::new, |id| id.to_vec());
            group.extend_from_slice(&payload.group_id);
            group
        });
        // A packet already seen as a relay is eligible for delivery once. A seen packet
        // without a queue row has already been delivered, including after a burn.
        let new = tx.execute(
            "INSERT OR IGNORE INTO seen VALUES (?1, ?2)",
            params![packet.packet_id, packet.expires_at],
        )? == 1;
        let relayed = tx.execute("DELETE FROM packets WHERE id=?1", [packet.packet_id])? == 1;
        if !new && !relayed {
            return Ok(false);
        }
        let burn_at: Option<i64> = tx
            .query_row(
                "SELECT burn_at FROM read_groups WHERE group_id=?1",
                [&group],
                |row| row.get(0),
            )
            .optional()?;
        let keep = burn_at.is_none_or(|time| time > i64::from(now));
        if keep {
            tx.execute(
                "INSERT INTO inbox VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    packet.packet_id,
                    bytes.as_slice(),
                    payload.burn_seconds,
                    group,
                    burn_at
                ],
            )?;
        }
        Ok(keep)
    }

    /// Start the first-read timer and atomically obtain the current payload.
    pub fn read(&mut self, id: [u8; 16], now: u32) -> Result<Option<InnerPayload>, QueueError> {
        self.sweep(now)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result = tx
            .query_row(
                "SELECT payload, burn_seconds, group_id, burn_at FROM inbox WHERE id=?1 AND (burn_at IS NULL OR burn_at>?2)",
                params![id, now],
                |row| {
                    Ok((
                        Zeroizing::new(row.get::<_, Vec<u8>>(0)?),
                        row.get::<_, u16>(1)?,
                        row.get::<_, Option<Vec<u8>>>(2)?,
                        row.get::<_, Option<i64>>(3)?,
                    ))
                },
            )
            .optional()?;
        let Some((bytes, seconds, group, started)) = result else {
            return Ok(None);
        };
        let payload = InnerPayload::decode(&bytes)?;
        if seconds != 0 && started.is_none() {
            let deadline = i64::from(now) + i64::from(seconds);
            if let Some(group) = group {
                tx.execute(
                    "INSERT INTO read_groups VALUES (?1, ?2)",
                    params![group, deadline],
                )?;
                tx.execute(
                    "UPDATE inbox SET burn_at=?2 WHERE group_id=?1 AND burn_at IS NULL",
                    params![group, deadline],
                )?;
            } else {
                tx.execute(
                    "UPDATE inbox SET burn_at=?2 WHERE id=?1",
                    params![id, deadline],
                )?;
            }
        }
        tx.commit()?;
        Ok(Some(payload))
    }

    pub fn sweep(&mut self, now: u32) -> Result<(), QueueError> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let burned = tx.execute("DELETE FROM inbox WHERE burn_at<=?1", [now])?;
        tx.execute("DELETE FROM seen WHERE expires<=?1", [now])?;
        if burned != 0 {
            tx.execute("INSERT INTO vacuum_pending DEFAULT VALUES", [])?;
        }
        let generation: Option<i64> =
            tx.query_row("SELECT max(generation) FROM vacuum_pending", [], |row| {
                row.get(0)
            })?;
        tx.commit()?;
        if let Some(generation) = generation {
            self.0.execute_batch("VACUUM")?;
            self.0.execute(
                "DELETE FROM vacuum_pending WHERE generation<=?1",
                [generation],
            )?;
        }
        Ok(())
    }
}
