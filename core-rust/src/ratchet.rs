//! Two-party Double Ratchet over the MuleNet v1 packet envelope.
use std::collections::BTreeMap;

use chacha20poly1305::{aead::KeyInit, XChaCha20Poly1305};
use hkdf::Hkdf;
use rand::rngs::OsRng;
use sha2::Sha256;
use subtle::ConstantTimeEq;
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

use crate::{
    crypto::{decrypt, encrypt, packet_header, sealed_cipher, ContactKey, Identity},
    wire::{InnerPayload, MeshPacket},
};

type Key = Zeroizing<[u8; 32]>;
const MAX_SKIPPED: usize = 256;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Session {
    local_hint: [u8; 4],
    peer_hint: [u8; 4],
    local_dh: StaticSecret,
    remote_dh: Option<[u8; 32]>,
    root: Key,
    send: Option<Key>,
    receive: Option<Key>,
    sent: u32,
    received: u32,
    previous_sent: u32,
    skipped: BTreeMap<([u8; 32], u32), Key>,
}

fn expand<const N: usize>(salt: Option<&[u8]>, secret: &[u8], info: &[u8]) -> Zeroizing<[u8; N]> {
    let mut key = Zeroizing::new([0; N]);
    Hkdf::<Sha256>::new(salt, secret)
        .expand(info, key.as_mut())
        .expect("fixed HKDF output");
    key
}

fn dh(secret: &StaticSecret, public: [u8; 32]) -> Result<Key, &'static str> {
    let shared = secret.diffie_hellman(&PublicKey::from(public));
    if !shared.was_contributory() {
        return Err("Non-contributory X25519 key");
    }
    Ok(Zeroizing::new(shared.to_bytes()))
}

fn initial_root(
    identity: &Identity,
    peer: &ContactKey,
    ephemeral_shared: &Key,
    initiator: &ContactKey,
    recipient: &ContactKey,
    packet: &MeshPacket,
) -> Result<Key, &'static str> {
    let static_shared = dh(&identity.exchange, peer.exchange_pub)?;
    let info = [
        b"MuleNet ratchet bootstrap v1".as_slice(),
        &initiator.signing_pub,
        &recipient.signing_pub,
        &packet.packet_id,
        &packet.ephemeral_pub,
        &packet.nonce[..8],
    ]
    .concat();
    Ok(expand(
        Some(static_shared.as_ref()),
        ephemeral_shared.as_ref(),
        &info,
    ))
}

fn marker(root: &Key) -> Zeroizing<[u8; 16]> {
    expand(None, root.as_ref(), b"MuleNet sender proof v1")
}

fn root_step(
    root: &Key,
    secret: &StaticSecret,
    public: [u8; 32],
) -> Result<(Key, Key), &'static str> {
    let shared = dh(secret, public)?;
    let hk = Hkdf::<Sha256>::new(Some(root.as_ref()), shared.as_ref());
    let mut next = Zeroizing::new([0; 32]);
    let mut chain = Zeroizing::new([0; 32]);
    hk.expand(b"MuleNet ratchet root v1", next.as_mut())
        .expect("fixed HKDF output");
    hk.expand(b"MuleNet ratchet chain v1", chain.as_mut())
        .expect("fixed HKDF output");
    Ok((next, chain))
}

fn chain_step(chain: &mut Key) -> Key {
    let message = expand(None, chain.as_ref(), b"MuleNet ratchet message v1");
    *chain = expand(None, chain.as_ref(), b"MuleNet ratchet next chain v1");
    message
}

impl Session {
    fn new(local_hint: [u8; 4], peer_hint: [u8; 4], local_dh: StaticSecret, root: Key) -> Self {
        Self {
            local_hint,
            peer_hint,
            local_dh,
            root,
            remote_dh: None,
            send: None,
            receive: None,
            sent: 0,
            received: 0,
            previous_sent: 0,
            skipped: BTreeMap::new(),
        }
    }

    /// Send a sealed initial packet that a recipient can associate with an imported contact.
    /// The initiator waits for a ratcheted reply before using the send chain.
    pub fn initiate(
        identity: &Identity,
        peer: &[u8],
        payload: &InnerPayload,
        ttl: u32,
        now: u32,
    ) -> Result<(Self, MeshPacket), &'static str> {
        let peer = ContactKey::decode(peer)?;
        let local = identity.contact();
        let ephemeral = StaticSecret::random_from_rng(OsRng);
        let mut packet = packet_header(
            peer.hint(),
            PublicKey::from(&ephemeral).to_bytes(),
            ttl,
            now,
        )?;
        let shared = dh(&ephemeral, peer.exchange_pub)?;
        let root = initial_root(identity, &peer, &shared, &local, &peer, &packet)?;
        packet.nonce[8..].copy_from_slice(marker(&root).as_ref());
        let cipher = sealed_cipher(&ephemeral, peer.exchange_pub, &peer.exchange_pub, &packet)?;
        encrypt(&mut packet, cipher, &Zeroizing::new(payload.encode()?))?;
        Ok((
            Self::new(local.hint(), peer.hint(), ephemeral, root),
            packet,
        ))
    }

    /// Check the sealed sender proof using an imported contact and prepare the reply chain.
    pub fn accept(
        identity: &Identity,
        peer: &[u8],
        packet: &MeshPacket,
        now: u32,
    ) -> Result<(Self, InnerPayload), &'static str> {
        let peer = ContactKey::decode(peer)?;
        let local = identity.contact();
        let shared = dh(&identity.exchange, packet.ephemeral_pub)?;
        let root = initial_root(identity, &peer, &shared, &peer, &local, packet)?;
        if !bool::from(marker(&root).as_ref().ct_eq(&packet.nonce[8..])) {
            return Err("Unrecognized sealed sender");
        }
        let payload = InnerPayload::decode(&Zeroizing::new(identity.open(packet, now)?))?;
        let fresh = StaticSecret::random_from_rng(OsRng);
        let (root, send) = root_step(&root, &fresh, packet.ephemeral_pub)?;
        let mut session = Self::new(local.hint(), peer.hint(), fresh, root);
        session.remote_dh = Some(packet.ephemeral_pub);
        session.send = Some(send);
        Ok((session, payload))
    }

    pub fn seal(
        &mut self,
        payload: &InnerPayload,
        ttl: u32,
        now: u32,
    ) -> Result<MeshPacket, &'static str> {
        let plaintext = Zeroizing::new(payload.encode()?);
        let mut packet = packet_header(
            self.peer_hint,
            PublicKey::from(&self.local_dh).to_bytes(),
            ttl,
            now,
        )?;
        let next = self
            .sent
            .checked_add(1)
            .ok_or("Ratchet send counter exhausted")?;
        packet.nonce[..4].copy_from_slice(&self.sent.to_be_bytes());
        packet.nonce[4..8].copy_from_slice(&self.previous_sent.to_be_bytes());
        let chain = self
            .send
            .as_mut()
            .ok_or("Waiting for the first ratchet reply")?;
        let message = chain_step(chain);
        encrypt(
            &mut packet,
            XChaCha20Poly1305::new((&*message).into()),
            &plaintext,
        )?;
        self.sent = next;
        Ok(packet)
    }

    pub fn open(&mut self, packet: &MeshPacket, now: u32) -> Result<InnerPayload, &'static str> {
        packet.validate()?;
        if packet.recipient_hint != self.local_hint || packet.expired(now) {
            return Err("Expired packet or recipient hint mismatch");
        }
        // Commit derived keys only after the AEAD and inner packet both validate.
        let mut candidate = self.clone();
        let message = candidate.receive_key(packet)?;
        let plaintext = Zeroizing::new(decrypt(
            packet,
            XChaCha20Poly1305::new((&*message).into()),
            now,
        )?);
        let payload = InnerPayload::decode(&plaintext)?;
        *self = candidate;
        Ok(payload)
    }

    fn receive_key(&mut self, packet: &MeshPacket) -> Result<Key, &'static str> {
        let remote = packet.ephemeral_pub;
        let index = u32::from_be_bytes(packet.nonce[..4].try_into().unwrap());
        if let Some(key) = self.skipped.remove(&(remote, index)) {
            return Ok(key);
        }
        if self.remote_dh != Some(remote) {
            let previous = u32::from_be_bytes(packet.nonce[4..8].try_into().unwrap());
            self.skip_to(previous)?;
            let (root, receive) = root_step(&self.root, &self.local_dh, remote)?;
            self.local_dh = StaticSecret::random_from_rng(OsRng);
            let (root, send) = root_step(&root, &self.local_dh, remote)?;
            self.remote_dh = Some(remote);
            self.root = root;
            self.receive = Some(receive);
            self.send = Some(send);
            self.previous_sent = self.sent;
            self.sent = 0;
            self.received = 0;
        }
        self.skip_to(index)?;
        self.received = self
            .received
            .checked_add(1)
            .ok_or("Ratchet receive counter exhausted")?;
        Ok(chain_step(self.receive.as_mut().ok_or("No receive chain")?))
    }

    fn skip_to(&mut self, target: u32) -> Result<(), &'static str> {
        let gap = target
            .checked_sub(self.received)
            .ok_or("Replayed or stale ratchet message")? as usize;
        if gap == 0 {
            return Ok(());
        }
        if gap > MAX_SKIPPED.saturating_sub(self.skipped.len()) {
            return Err("Ratchet skipped-key limit exceeded");
        }
        let remote = self.remote_dh.ok_or("No remote ratchet key")?;
        let chain = self.receive.as_mut().ok_or("No receive chain")?;
        for index in self.received..target {
            self.skipped.insert((remote, index), chain_step(chain));
        }
        self.received = target;
        Ok(())
    }
}
