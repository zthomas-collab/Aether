use std::{fs, io::Cursor};

use image::{DynamicImage, ImageFormat};
use tempfile::tempdir;
use x25519_dalek::StaticSecret;

use crate::{
    chunks::{chunk_webp, missing_chunks, prepare_image, Reassembly, CHUNK_BYTES},
    crypto::{open_message, seal_message, ContactKey, Identity},
    queue::Queue,
    ratchet::Session,
    wire::{decode_batch, encode_batch, InnerPayload, MeshPacket, LZ4, NONE},
};

const NOW: u32 = 1_800_000_000;
const DB_KEY: [u8; 32] = [0x6f; 32];

fn sealed(recipient: &Identity, payload: &InnerPayload, ttl: u32) -> MeshPacket {
    let contact = recipient.contact();
    seal_message(
        &contact.exchange_pub,
        contact.hint(),
        &payload.encode().unwrap(),
        ttl,
        NOW,
    )
    .unwrap()
}

#[test]
fn identities_roundtrip_and_bind_exchange_key() {
    let alice = Identity::generate();
    let bob = Identity::generate();
    let alice_key = alice.contact();
    assert_ne!(alice_key.signing_pub, bob.contact().signing_pub);
    assert_ne!(alice_key.exchange_pub, bob.contact().exchange_pub);
    assert_eq!(
        alice_key,
        Identity::from_secret_bytes(&alice.secret_bytes()[..])
            .unwrap()
            .contact()
    );
    assert_eq!(ContactKey::decode(&alice_key.encode()).unwrap(), alice_key);
    let account_id = alice_key.account_id().replace('-', "");
    assert_eq!(account_id.len(), 26);
    let alphabet = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let decoded = account_id.bytes().fold(0u128, |value, digit| {
        value * 32
            + alphabet
                .iter()
                .position(|candidate| *candidate == digit)
                .unwrap() as u128
    });
    assert_eq!(decoded.to_be_bytes(), alice_key.id_bytes());
    assert_eq!(alice_key.hint(), alice_key.id_bytes()[..4]);
    let mut forged = alice_key.encode();
    forged[32] ^= 1;
    assert!(ContactKey::decode(&forged).is_err());
}

#[test]
fn seals_and_authenticates_every_immutable_header_field() {
    let recipient = Identity::generate();
    let text = InnerPayload::text("a private message", 23).unwrap();
    let packet = sealed(&recipient, &text, 60);
    assert_eq!(
        InnerPayload::decode(&open_message(&recipient.exchange, &packet, NOW).unwrap()).unwrap(),
        text
    );
    assert!(open_message(&Identity::generate().exchange, &packet, NOW).is_err());
    assert!(recipient.open(&packet, NOW + 60).is_err());
    let mut forwarded = packet.clone();
    forwarded.hop_count = 15;
    assert_eq!(
        recipient.open(&forwarded, NOW).unwrap(),
        text.encode().unwrap()
    );
    for index in [2, 18, 22, 23, 27, 59, 83] {
        let mut tampered = packet.encode().unwrap();
        tampered[index] ^= 1;
        if let Ok(parsed) = MeshPacket::decode(&tampered) {
            assert!(open_message(&recipient.exchange, &parsed, NOW).is_err());
        }
    }
    let mut noncontributory = packet;
    noncontributory.ephemeral_pub = [0; 32];
    assert!(recipient.open(&noncontributory, NOW).is_err());
    assert!(seal_message(&[0; 32], [0; 4], b"invalid", 1, NOW).is_err());
    assert!(seal_message(&recipient.contact().exchange_pub, [0; 4], b"x", 1, u32::MAX).is_err());
}

#[test]
fn exact_outer_and_inner_layout_and_framing() {
    let text = InnerPayload::text("Hi", 0x1234).unwrap();
    let expected = [1, 0, 0x12, 0x34, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, b'H', b'i'];
    assert_eq!(text.encode().unwrap(), expected);
    assert_eq!(InnerPayload::decode(&expected).unwrap(), text);

    let mut id = [0x55; 16];
    id[6] = 0x45;
    id[8] = 0x95;
    let packet = MeshPacket {
        packet_id: id,
        recipient_hint: [1, 2, 3, 4],
        hop_count: 7,
        max_hops: 15,
        expires_at: 0x1234_5678,
        ephemeral_pub: [0x88; 32],
        nonce: [0x44; 24],
        ciphertext: vec![0xaa; 32],
    };
    let expected = [
        &[0x4d, 1][..],
        &id,
        &[1, 2, 3, 4, 0x7f, 0x12, 0x34, 0x56, 0x78],
        &[0x88; 32],
        &[0x44; 24],
        &[0xaa; 32],
    ]
    .concat();
    assert_eq!(packet.encode().unwrap(), expected);
    assert_eq!(MeshPacket::decode(&expected).unwrap(), packet);
    for end in 0..99 {
        assert!(MeshPacket::decode(&expected[..end]).is_err());
    }
    let mut small = packet.clone();
    small.ciphertext.pop();
    let batch = encode_batch(&[packet.clone(), small.clone()]).unwrap();
    assert_eq!(u32::from_be_bytes(batch[..4].try_into().unwrap()), 114);
    assert_eq!(decode_batch(&batch).unwrap(), vec![small, packet]);
    assert!(decode_batch(&batch[..batch.len() - 1]).is_err());
}

#[test]
fn lz4_threshold_uses_bytes_and_enforces_output_limit() {
    let short = "é".repeat(59) + "a";
    assert_eq!(short.len(), 119);
    let raw = InnerPayload::text(&short, 0).unwrap();
    assert_eq!(raw.compression, NONE);
    assert_eq!(raw.decode_text().unwrap(), short);
    let long = "é".repeat(60);
    let mut compressed = InnerPayload::text(&long, 5).unwrap();
    assert_eq!(compressed.compression, LZ4);
    assert_eq!(compressed.decode_text().unwrap(), long);
    compressed.data[..4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(compressed.encode().is_err());
    assert!(compressed.decode_text().is_err());
}

#[test]
fn chunks_resume_out_of_order_and_reassemble() {
    let data: Vec<u8> = (0..CHUNK_BYTES * 2 + 1).map(|n| n as u8).collect();
    let chunks = chunk_webp(&data, 10).unwrap();
    assert_eq!(chunks.len(), 3);
    assert_eq!(chunks[0].data.len(), CHUNK_BYTES);
    assert_eq!(chunks[2].data.len(), 1);
    let mut image = Reassembly::new(chunks[2].clone()).unwrap();
    assert!(image.finish().is_none());
    assert_eq!(image.ack().data, vec![4]);
    assert_eq!(
        missing_chunks(&image.ack(), &chunks[0].group_id, 3).unwrap(),
        vec![0, 1]
    );
    image.insert(chunks[0].clone()).unwrap();
    image.insert(chunks[0].clone()).unwrap();
    let mut conflicting = chunks[0].clone();
    conflicting.data[0] ^= 1;
    assert!(image.insert(conflicting).is_err());
    image.insert(chunks[1].clone()).unwrap();
    assert_eq!(image.finish().unwrap(), data);
    let mut bad_ack = image.ack();
    bad_ack.data[0] |= 0x80;
    assert!(bad_ack.encode().is_err());
}

#[test]
fn image_pipeline_applies_orientation_and_removes_exif() {
    let mut jpeg = Cursor::new(Vec::new());
    DynamicImage::new_rgb8(800, 400)
        .write_to(&mut jpeg, ImageFormat::Jpeg)
        .unwrap();
    let jpeg = jpeg.into_inner();
    let mut exif =
        b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0".to_vec();
    let mut with_exif = vec![0xff, 0xd8, 0xff, 0xe1];
    with_exif.extend(((exif.len() + 2) as u16).to_be_bytes());
    with_exif.append(&mut exif);
    with_exif.extend_from_slice(&jpeg[2..]);
    let chunks = prepare_image(&with_exif, 10).unwrap();
    let webp: Vec<u8> = chunks.into_iter().flat_map(|chunk| chunk.data).collect();
    assert_eq!(&webp[..4], b"RIFF");
    assert_eq!(&webp[8..12], b"WEBP");
    assert!(!webp.windows(4).any(|window| window == b"EXIF"));
    let image = image::load_from_memory(&webp).unwrap();
    assert_eq!((image.width(), image.height()), (360, 720));
}

#[test]
fn encrypted_queue_persists_identity_grants_and_burn_deadlines() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("messages.db");
    let mut db = Queue::open(&path, &DB_KEY).unwrap();
    let recipient = db.identity().unwrap();
    let contact = recipient.contact();
    let text = InnerPayload::text("a secret held in SQLCipher", 10).unwrap();
    let packet = sealed(&recipient, &text, 100);
    assert!(db.enqueue_origin(&packet, NOW).unwrap());
    assert!(!db.ingest(&packet, 6, NOW).unwrap());
    let id = packet.packet_id;
    let first = db.reserve(id, [1; 16], false, NOW).unwrap().unwrap();
    assert_eq!(first.copies, 3);
    assert_eq!(MeshPacket::decode(&first.packet).unwrap().hop_count, 1);
    drop(db);

    let bytes = fs::read(&path).unwrap();
    assert!(!bytes.starts_with(b"SQLite format 3"));
    assert!(Queue::open(&path, &[0x17; 32]).is_err());
    let mut db = Queue::open(&path, &DB_KEY).unwrap();
    assert_eq!(db.identity().unwrap().contact(), contact);
    let retry = db.reserve(id, [1; 16], false, NOW).unwrap().unwrap();
    assert_eq!((retry.copies, retry.packet), (first.copies, first.packet));
    db.confirm(id, [1; 16]).unwrap();
    assert!(db.reserve(id, [1; 16], false, NOW).unwrap().is_none());
    for peer in [2, 3] {
        assert_eq!(
            db.reserve(id, [peer; 16], false, NOW)
                .unwrap()
                .unwrap()
                .copies,
            1
        );
    }
    assert!(db.reserve(id, [4; 16], false, NOW).unwrap().is_none());
    assert_eq!(
        db.reserve(id, [4; 16], true, NOW).unwrap().unwrap().copies,
        1
    );
    assert!(db.reserve(id, [5; 16], true, NOW).unwrap().is_none());
    assert_eq!(
        decode_batch(&db.bridge_batch(NOW).unwrap()).unwrap(),
        vec![packet.clone()]
    );
    db.confirm_bridge(&[id]).unwrap();
    assert!(db.bridge_batch(NOW).unwrap().is_empty());
    assert!(db.deliver(&packet, &text, NOW).unwrap());
    assert_eq!(db.next_burn_at().unwrap(), None);
    assert_eq!(db.read(id, NOW + 2).unwrap(), Some(text.clone()));
    assert_eq!(db.next_burn_at().unwrap(), Some(i64::from(NOW + 12)));
    assert_eq!(db.read(id, NOW + 9).unwrap(), Some(text.clone()));
    drop(db);

    let mut db = Queue::open(&path, &DB_KEY).unwrap();
    assert_eq!(db.read(id, NOW + 12).unwrap(), None);
    assert_eq!(db.next_burn_at().unwrap(), None);
    assert!(!db.deliver(&packet, &text, NOW + 12).unwrap());
    db.sweep(NOW + 100).unwrap();
    assert!(db.inventory(NOW + 100).unwrap().is_empty());
}

#[test]
fn burned_image_group_rejects_late_chunks() {
    let mut db = Queue::open(":memory:", &DB_KEY).unwrap();
    let recipient = db.identity().unwrap();
    let chunks = chunk_webp(&vec![1; CHUNK_BYTES + 10], 3).unwrap();
    let first = sealed(&recipient, &chunks[0], 10);
    let last = sealed(&recipient, &chunks[1], 100);
    assert!(db.deliver(&first, &chunks[0], NOW).unwrap());
    assert_eq!(
        db.read(first.packet_id, NOW).unwrap(),
        Some(chunks[0].clone())
    );
    db.sweep(NOW + 20).unwrap();
    assert!(!db.deliver(&last, &chunks[1], NOW + 20).unwrap());
    assert_eq!(db.read(last.packet_id, NOW + 20).unwrap(), None);
}

#[test]
fn ratchet_upgrades_on_reply_and_handles_out_of_order_packets() {
    let alice = Identity::generate();
    let bob = Identity::generate();
    let msg = InnerPayload::text("hello", 12).unwrap();
    let (mut a, initial) =
        Session::initiate(&alice, &bob.contact().encode(), &msg, 60, NOW).unwrap();
    assert!(a.seal(&msg, 60, NOW).is_err());
    assert!(Session::accept(
        &bob,
        &Identity::generate().contact().encode(),
        &initial,
        NOW
    )
    .is_err());
    let (mut b, opened) = Session::accept(&bob, &alice.contact().encode(), &initial, NOW).unwrap();
    assert_eq!(opened, msg);
    let one = b.seal(&msg, 60, NOW).unwrap();
    let two = b.seal(&msg, 60, NOW).unwrap();
    let mut forged = two.clone();
    forged.ciphertext[0] ^= 1;
    assert!(a.open(&forged, NOW).is_err());
    assert_eq!(a.open(&two, NOW).unwrap(), msg);
    let response = a.seal(&msg, 60, NOW).unwrap();
    assert_eq!(b.open(&response, NOW).unwrap(), msg);
    let new_chain = b.seal(&msg, 60, NOW).unwrap();
    assert_ne!(one.ephemeral_pub, new_chain.ephemeral_pub);
    assert_eq!(a.open(&new_chain, NOW).unwrap(), msg);
    assert_eq!(a.open(&one, NOW).unwrap(), msg);
    assert!(a.open(&one, NOW).is_err());
}

#[test]
fn persisted_ratchet_and_packets_survive_reopen() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("alice.db");
    let mut a = Queue::open(&path, &DB_KEY).unwrap();
    let mut b = Queue::open(":memory:", &DB_KEY).unwrap();
    let alice = a.identity().unwrap();
    let bob = b.identity().unwrap();
    let msg = InnerPayload::text("upgrade", 0).unwrap();
    let session = a
        .initiate(&alice, &bob.contact().encode(), &msg, 60, NOW)
        .unwrap();
    let initial = decode_batch(&a.bridge_batch(NOW).unwrap())
        .unwrap()
        .remove(0);
    assert_eq!(session, initial.packet_id);
    assert!(b
        .accept(&bob, &alice.contact().encode(), &initial, NOW)
        .unwrap());
    assert!(!b
        .accept(&bob, &alice.contact().encode(), &initial, NOW)
        .unwrap());
    b.send(session, &msg, 60, NOW).unwrap();
    let reply = decode_batch(&b.bridge_batch(NOW).unwrap())
        .unwrap()
        .remove(0);
    drop(a);
    let mut a = Queue::open(&path, &DB_KEY).unwrap();
    assert!(a.receive(session, &reply, NOW).unwrap());
    assert!(!a.receive(session, &reply, NOW).unwrap());
    assert_eq!(a.read(reply.packet_id, NOW).unwrap(), Some(msg.clone()));
    a.sweep(NOW + 60).unwrap();
    assert_eq!(a.read(reply.packet_id, NOW + 60).unwrap(), Some(msg));
}

#[test]
fn plain_open_accepts_the_requested_raw_api() {
    let secret = StaticSecret::from([7; 32]);
    let public = x25519_dalek::PublicKey::from(&secret);
    let packet = seal_message(public.as_bytes(), [0xa1; 4], b"raw", 1, NOW).unwrap();
    assert_eq!(open_message(&secret, &packet, NOW).unwrap(), b"raw");
}

#[test]
fn direct_confirmation_retires_remaining_local_copies() {
    let mut db = Queue::open(":memory:", &DB_KEY).unwrap();
    let recipient = Identity::generate();
    let packet = sealed(&recipient, &InnerPayload::text("delivered", 0).unwrap(), 60);
    let peer = recipient.contact().id_bytes();
    db.enqueue_origin(&packet, NOW).unwrap();
    assert!(db
        .reserve(packet.packet_id, peer, true, NOW)
        .unwrap()
        .is_some());
    db.confirm(packet.packet_id, peer).unwrap();
    assert!(db.packet(packet.packet_id, NOW).unwrap().is_none());
    assert!(db
        .reserve(packet.packet_id, [1; 16], false, NOW)
        .unwrap()
        .is_none());
    assert!(!db.ingest(&packet, 1, NOW).unwrap());
}

#[test]
fn bridge_batch_prioritizes_smaller_frames_and_skips_expired_or_uploaded_packets() {
    let mut db = Queue::open(":memory:", &DB_KEY).unwrap();
    let recipient = Identity::generate();
    let small = sealed(&recipient, &InnerPayload::text("short", 0).unwrap(), 40);
    let expired = sealed(&recipient, &InnerPayload::text("old", 0).unwrap(), 1);
    let uploaded = sealed(&recipient, &InnerPayload::text("sent", 0).unwrap(), 40);
    let chunks = chunk_webp(&vec![0; CHUNK_BYTES + 150], 0).unwrap();
    let large = sealed(&recipient, &chunks[0], 40);
    let medium = sealed(&recipient, &chunks[1], 40);
    for packet in [&large, &medium, &uploaded, &small, &expired] {
        assert!(db.enqueue_origin(packet, NOW).unwrap());
    }
    db.confirm_bridge(&[uploaded.packet_id]).unwrap();

    let batch = db.bridge_batch(NOW + 1).unwrap();
    assert_eq!(decode_batch(&batch).unwrap(), vec![small, medium, large]);
}
