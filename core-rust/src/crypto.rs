use blake2::{Blake2b512, Digest};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    XChaCha20Poly1305, XNonce,
};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use hkdf::Hkdf;
use rand::{rngs::OsRng, RngCore};
use sha2::Sha256;
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

use crate::wire::{MeshPacket, MAX_CIPHERTEXT_BYTES, MAX_HOPS, TAG_LEN};

const CONTACT_DOMAIN: &[u8] = b"MuleNet contact v1";
const SEALED_DOMAIN: &[u8] = b"MuleNet sealed packet v1";

pub struct Identity {
    signing: SigningKey,
    pub(crate) exchange: StaticSecret,
}

impl Identity {
    pub fn generate() -> Self {
        Self {
            signing: SigningKey::generate(&mut OsRng),
            exchange: StaticSecret::random_from_rng(OsRng),
        }
    }

    pub fn from_secret_bytes(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() != 64 {
            return Err("Invalid identity length");
        }
        let mut exchange = Zeroizing::new([0; 32]);
        exchange.copy_from_slice(&bytes[32..]);
        Ok(Self {
            signing: SigningKey::from_bytes(bytes[..32].try_into().unwrap()),
            exchange: StaticSecret::from(*exchange),
        })
    }

    pub fn secret_bytes(&self) -> Zeroizing<[u8; 64]> {
        let mut bytes = Zeroizing::new([0; 64]);
        bytes[..32].copy_from_slice(self.signing.as_bytes());
        bytes[32..].copy_from_slice(self.exchange.as_bytes());
        bytes
    }

    pub fn contact(&self) -> ContactKey {
        let signing_pub = self.signing.verifying_key().to_bytes();
        let exchange_pub = PublicKey::from(&self.exchange).to_bytes();
        let signature = self.signing.sign(&[CONTACT_DOMAIN, &exchange_pub].concat());
        ContactKey {
            signing_pub,
            exchange_pub,
            signature: signature.to_bytes(),
        }
    }

    pub fn open(&self, packet: &MeshPacket, now: u32) -> Result<Vec<u8>, &'static str> {
        if packet.recipient_hint != self.contact().hint() {
            return Err("Recipient hint mismatch");
        }
        open_message(&self.exchange, packet, now)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContactKey {
    pub signing_pub: [u8; 32],
    pub exchange_pub: [u8; 32],
    pub signature: [u8; 64],
}

impl ContactKey {
    pub fn encode(&self) -> Vec<u8> {
        [&self.signing_pub[..], &self.exchange_pub, &self.signature].concat()
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() != 128 {
            return Err("Invalid contact length");
        }
        let key = Self {
            signing_pub: bytes[..32].try_into().unwrap(),
            exchange_pub: bytes[32..64].try_into().unwrap(),
            signature: bytes[64..].try_into().unwrap(),
        };
        let verifying =
            VerifyingKey::from_bytes(&key.signing_pub).map_err(|_| "Invalid signing key")?;
        verifying
            .verify_strict(
                &[CONTACT_DOMAIN, &key.exchange_pub].concat(),
                &Signature::from_bytes(&key.signature),
            )
            .map_err(|_| "Invalid contact signature")?;
        Ok(key)
    }

    pub fn id_bytes(&self) -> [u8; 16] {
        Blake2b512::digest(self.signing_pub)[..16]
            .try_into()
            .unwrap()
    }

    pub fn hint(&self) -> [u8; 4] {
        self.id_bytes()[..4].try_into().unwrap()
    }

    pub fn account_id(&self) -> String {
        const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
        let mut value = u128::from_be_bytes(self.id_bytes());
        let mut digits = [b'0'; 26];
        for digit in digits.iter_mut().rev() {
            *digit = ALPHABET[(value & 31) as usize];
            value >>= 5;
        }
        digits
            .chunks(4)
            .map(|part| std::str::from_utf8(part).unwrap())
            .collect::<Vec<_>>()
            .join("-")
    }
}

pub(crate) fn packet_header(
    recipient_hint: [u8; 4],
    ephemeral_pub: [u8; 32],
    ttl_seconds: u32,
    now: u32,
) -> Result<MeshPacket, &'static str> {
    let expires_at = now
        .checked_add(ttl_seconds)
        .filter(|expiry| *expiry > now)
        .ok_or("Invalid expiration")?;
    let mut nonce = [0; 24];
    let mut packet_id = [0; 16];
    OsRng.fill_bytes(&mut nonce);
    OsRng.fill_bytes(&mut packet_id);
    packet_id[6] = (packet_id[6] & 15) | 0x40;
    packet_id[8] = (packet_id[8] & 63) | 0x80;
    Ok(MeshPacket {
        packet_id,
        recipient_hint,
        hop_count: 0,
        max_hops: MAX_HOPS,
        expires_at,
        ephemeral_pub,
        nonce,
        ciphertext: Vec::new(),
    })
}

pub(crate) fn sealed_cipher(
    secret: &StaticSecret,
    other_pub: [u8; 32],
    recipient_pub: &[u8; 32],
    packet: &MeshPacket,
) -> Result<XChaCha20Poly1305, &'static str> {
    let shared = secret.diffie_hellman(&PublicKey::from(other_pub));
    if !shared.was_contributory() {
        return Err("Non-contributory X25519 key");
    }
    let info = [SEALED_DOMAIN, &packet.ephemeral_pub, recipient_pub].concat();
    let mut key = Zeroizing::new([0; 32]);
    Hkdf::<Sha256>::new(None, shared.as_bytes())
        .expand(&info, key.as_mut())
        .map_err(|_| "Key derivation failed")?;
    Ok(XChaCha20Poly1305::new((&*key).into()))
}

pub(crate) fn encrypt(
    packet: &mut MeshPacket,
    cipher: XChaCha20Poly1305,
    plaintext: &[u8],
) -> Result<(), &'static str> {
    if plaintext.len() > MAX_CIPHERTEXT_BYTES - TAG_LEN {
        return Err("Plaintext exceeds byte limit");
    }
    packet.ciphertext = cipher
        .encrypt(
            XNonce::from_slice(&packet.nonce),
            Payload {
                msg: plaintext,
                aad: &packet.aad(),
            },
        )
        .map_err(|_| "Encryption failure")?;
    Ok(())
}

pub(crate) fn decrypt(
    packet: &MeshPacket,
    cipher: XChaCha20Poly1305,
    now: u32,
) -> Result<Vec<u8>, &'static str> {
    packet.validate()?;
    if packet.expired(now) {
        return Err("Packet expired");
    }
    cipher
        .decrypt(
            XNonce::from_slice(&packet.nonce),
            Payload {
                msg: &packet.ciphertext,
                aad: &packet.aad(),
            },
        )
        .map_err(|_| "Authentication failed")
}

pub fn seal_message(
    recipient_pub_bytes: &[u8; 32],
    recipient_hint: [u8; 4],
    plaintext: &[u8],
    ttl_seconds: u32,
    now_unix: u32,
) -> Result<MeshPacket, &'static str> {
    let ephemeral = StaticSecret::random_from_rng(OsRng);
    let mut packet = packet_header(
        recipient_hint,
        PublicKey::from(&ephemeral).to_bytes(),
        ttl_seconds,
        now_unix,
    )?;
    let cipher = sealed_cipher(
        &ephemeral,
        *recipient_pub_bytes,
        recipient_pub_bytes,
        &packet,
    )?;
    encrypt(&mut packet, cipher, plaintext)?;
    Ok(packet)
}

pub fn open_message(
    recipient_secret: &StaticSecret,
    packet: &MeshPacket,
    now_unix: u32,
) -> Result<Vec<u8>, &'static str> {
    let recipient_pub = PublicKey::from(recipient_secret).to_bytes();
    let cipher = sealed_cipher(
        recipient_secret,
        packet.ephemeral_pub,
        &recipient_pub,
        packet,
    )?;
    decrypt(packet, cipher, now_unix)
}
