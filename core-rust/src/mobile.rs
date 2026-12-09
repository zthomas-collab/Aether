use std::sync::{Arc, Mutex, MutexGuard};

use zeroize::Zeroizing;

use crate::{
    chunks::{self, Reassembly},
    crypto::{seal_message, ContactKey, Identity},
    queue::{Queue, Transfer},
    wire::{decode_batch, InnerPayload, MeshPacket},
};

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum CoreError {
    #[error("{message}")]
    Failed { message: String },
}

impl From<&'static str> for CoreError {
    fn from(message: &'static str) -> Self {
        Self::Failed {
            message: message.into(),
        }
    }
}

impl From<crate::queue::QueueError> for CoreError {
    fn from(error: crate::queue::QueueError) -> Self {
        match error {
            crate::queue::QueueError::Invalid(message) => message.into(),
            crate::queue::QueueError::Database(_) => "Queue database operation failed".into(),
        }
    }
}

fn bytes<const N: usize>(input: &[u8]) -> Result<[u8; N], CoreError> {
    input
        .try_into()
        .map_err(|_| "Invalid fixed-width field length".into())
}

fn lock<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, CoreError> {
    mutex.lock().map_err(|_| "Core state unavailable".into())
}

#[derive(uniffi::Record)]
pub struct Contact {
    pub account_id: String,
    pub account_bytes: Vec<u8>,
    pub hint: Vec<u8>,
    pub bundle: Vec<u8>,
}

impl From<ContactKey> for Contact {
    fn from(key: ContactKey) -> Self {
        Self {
            account_id: key.account_id(),
            account_bytes: key.id_bytes().to_vec(),
            hint: key.hint().to_vec(),
            bundle: key.encode(),
        }
    }
}

#[derive(uniffi::Record)]
pub struct PacketMetadata {
    pub id: Vec<u8>,
    pub hint: Vec<u8>,
    pub expires_at: u32,
    pub hop_count: u8,
}

#[derive(uniffi::Object)]
pub struct LocalQueue(Mutex<Queue>);

#[uniffi::export]
impl LocalQueue {
    #[uniffi::constructor]
    pub fn open(path: String, key: Vec<u8>) -> Result<Arc<Self>, CoreError> {
        let key = Zeroizing::new(key);
        let fixed = Zeroizing::new(bytes::<32>(&key)?);
        Ok(Arc::new(Self(Mutex::new(Queue::open(path, &fixed)?))))
    }

    pub fn identity(&self) -> Result<Arc<LocalIdentity>, CoreError> {
        Ok(Arc::new(LocalIdentity(lock(&self.0)?.identity()?)))
    }

    pub fn enqueue_origin(&self, packet: Vec<u8>, now: u32) -> Result<bool, CoreError> {
        Ok(lock(&self.0)?.enqueue_origin(&MeshPacket::decode(&packet)?, now)?)
    }

    pub fn ingest(&self, packet: Vec<u8>, copies: u8, now: u32) -> Result<bool, CoreError> {
        Ok(lock(&self.0)?.ingest(&MeshPacket::decode(&packet)?, copies, now)?)
    }

    pub fn inventory(&self, now: u32) -> Result<Vec<Vec<u8>>, CoreError> {
        Ok(lock(&self.0)?.inventory(now)?)
    }

    pub fn packet(&self, id: Vec<u8>, now: u32) -> Result<Option<Vec<u8>>, CoreError> {
        Ok(lock(&self.0)?.packet(bytes(&id)?, now)?)
    }

    pub fn inbox_ids(&self, now: u32) -> Result<Vec<Vec<u8>>, CoreError> {
        Ok(lock(&self.0)?.inbox_ids(now)?)
    }

    pub fn candidates(&self, hint: Vec<u8>, now: u32) -> Result<Vec<Vec<u8>>, CoreError> {
        Ok(lock(&self.0)?.candidates(bytes(&hint)?, now)?)
    }

    pub fn reserve(
        &self,
        id: Vec<u8>,
        peer: Vec<u8>,
        direct: bool,
        now: u32,
    ) -> Result<Option<Transfer>, CoreError> {
        Ok(lock(&self.0)?.reserve(bytes(&id)?, bytes(&peer)?, direct, now)?)
    }

    pub fn confirm(&self, id: Vec<u8>, peer: Vec<u8>) -> Result<(), CoreError> {
        Ok(lock(&self.0)?.confirm(bytes(&id)?, bytes(&peer)?)?)
    }

    pub fn bridge_batch(&self, now: u32) -> Result<Vec<u8>, CoreError> {
        Ok(lock(&self.0)?.bridge_batch(now)?)
    }

    pub fn confirm_bridge(&self, ids: Vec<Vec<u8>>) -> Result<(), CoreError> {
        let ids = ids
            .iter()
            .map(|id| bytes(id))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(lock(&self.0)?.confirm_bridge(&ids)?)
    }

    pub fn deliver_sealed(
        &self,
        identity: &LocalIdentity,
        packet: Vec<u8>,
        now: u32,
    ) -> Result<bool, CoreError> {
        let packet = MeshPacket::decode(&packet)?;
        let payload = InnerPayload::decode(&Zeroizing::new(identity.0.open(&packet, now)?))?;
        Ok(lock(&self.0)?.deliver(&packet, &payload, now)?)
    }

    pub fn initiate(
        &self,
        identity: &LocalIdentity,
        peer: Vec<u8>,
        payload: InnerPayload,
        ttl: u32,
        now: u32,
    ) -> Result<Vec<u8>, CoreError> {
        Ok(lock(&self.0)?
            .initiate(&identity.0, &peer, &payload, ttl, now)?
            .to_vec())
    }

    pub fn accept(
        &self,
        identity: &LocalIdentity,
        peer: Vec<u8>,
        packet: Vec<u8>,
        now: u32,
    ) -> Result<bool, CoreError> {
        Ok(lock(&self.0)?.accept(&identity.0, &peer, &MeshPacket::decode(&packet)?, now)?)
    }

    pub fn send(
        &self,
        session: Vec<u8>,
        payload: InnerPayload,
        ttl: u32,
        now: u32,
    ) -> Result<Vec<u8>, CoreError> {
        Ok(lock(&self.0)?
            .send(bytes(&session)?, &payload, ttl, now)?
            .to_vec())
    }

    pub fn receive(&self, session: Vec<u8>, packet: Vec<u8>, now: u32) -> Result<bool, CoreError> {
        Ok(lock(&self.0)?.receive(bytes(&session)?, &MeshPacket::decode(&packet)?, now)?)
    }

    pub fn next_burn_at(&self) -> Result<Option<i64>, CoreError> {
        Ok(lock(&self.0)?.next_burn_at()?)
    }

    pub fn read(&self, id: Vec<u8>, now: u32) -> Result<Option<InnerPayload>, CoreError> {
        Ok(lock(&self.0)?.read(bytes(&id)?, now)?)
    }

    pub fn sweep(&self, now: u32) -> Result<(), CoreError> {
        Ok(lock(&self.0)?.sweep(now)?)
    }
}

#[derive(uniffi::Object)]
pub struct LocalIdentity(Identity);

#[uniffi::export]
impl LocalIdentity {
    pub fn contact(&self) -> Contact {
        self.0.contact().into()
    }

    pub fn open(&self, packet: Vec<u8>, now: u32) -> Result<InnerPayload, CoreError> {
        let packet = MeshPacket::decode(&packet)?;
        Ok(InnerPayload::decode(&Zeroizing::new(
            self.0.open(&packet, now)?,
        ))?)
    }
}

#[uniffi::export]
pub fn import_contact(bundle: Vec<u8>) -> Result<Contact, CoreError> {
    Ok(ContactKey::decode(&bundle)?.into())
}

#[uniffi::export]
pub fn text_payload(text: String, burn_seconds: u16) -> Result<InnerPayload, CoreError> {
    Ok(InnerPayload::text(&text, burn_seconds)?)
}

#[uniffi::export]
pub fn decode_text(payload: InnerPayload) -> Result<String, CoreError> {
    Ok(payload.decode_text()?)
}

#[uniffi::export]
pub fn image_payloads(encoded: Vec<u8>, burn_seconds: u16) -> Result<Vec<InnerPayload>, CoreError> {
    Ok(chunks::prepare_image(&encoded, burn_seconds)?)
}

#[uniffi::export]
pub fn chunks_missing(ack: InnerPayload, group: Vec<u8>, total: u8) -> Result<Vec<u8>, CoreError> {
    Ok(chunks::missing_chunks(&ack, &group, total)?)
}

#[derive(uniffi::Object)]
pub struct ImageReassembly(Mutex<Reassembly>);

#[uniffi::export]
impl ImageReassembly {
    #[uniffi::constructor]
    pub fn new(first: InnerPayload) -> Result<Arc<Self>, CoreError> {
        Ok(Arc::new(Self(Mutex::new(Reassembly::new(first)?))))
    }

    pub fn insert(&self, chunk: InnerPayload) -> Result<(), CoreError> {
        Ok(lock(&self.0)?.insert(chunk)?)
    }

    pub fn ack(&self) -> Result<InnerPayload, CoreError> {
        Ok(lock(&self.0)?.ack())
    }

    pub fn finish(&self) -> Result<Option<Vec<u8>>, CoreError> {
        Ok(lock(&self.0)?.finish())
    }
}

#[uniffi::export]
pub fn seal_payload(
    peer: Vec<u8>,
    payload: InnerPayload,
    ttl: u32,
    now: u32,
) -> Result<Vec<u8>, CoreError> {
    let contact = ContactKey::decode(&peer)?;
    let plaintext = Zeroizing::new(payload.encode()?);
    Ok(seal_message(&contact.exchange_pub, contact.hint(), &plaintext, ttl, now)?.encode()?)
}

#[uniffi::export]
pub fn inspect_packet(packet: Vec<u8>) -> Result<PacketMetadata, CoreError> {
    let packet = MeshPacket::decode(&packet)?;
    Ok(PacketMetadata {
        id: packet.packet_id.to_vec(),
        hint: packet.recipient_hint.to_vec(),
        expires_at: packet.expires_at,
        hop_count: packet.hop_count,
    })
}

#[uniffi::export]
pub fn unpack_bridge_batch(batch: Vec<u8>) -> Result<Vec<Vec<u8>>, CoreError> {
    Ok(decode_batch(&batch)?
        .iter()
        .map(MeshPacket::encode)
        .collect::<Result<_, _>>()?)
}
