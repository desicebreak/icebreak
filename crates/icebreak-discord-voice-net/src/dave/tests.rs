use serenity_voice_model::payload::{
    DaveExecuteTransition, DavePrepareEpoch, DavePrepareTransition,
};

use super::*;

#[test]
fn a_frame_in_the_clear_keeps_the_buffer_it_came_in() {
    // A call hears hundreds of packets a second, and a stream sends 50
    // frames of its own: the one that needs no end-to-end encryption is
    // the caller's own bytes, not a copy of them.
    let mut dave = Dave::new(1, 2);
    let frame = [0xf8, 0xff, 0xfe];
    assert!(matches!(dave.encrypt_opus(&frame), Some(Cow::Borrowed(_))));
    assert!(matches!(
        dave.decrypt_opus(2, &frame),
        Some(Cow::Borrowed(_))
    ));
    // And once the group is being made, a frame in the clear passes too.
    dave.start(1);
    assert!(matches!(
        dave.decrypt_opus(2, &frame),
        Some(Cow::Borrowed(_))
    ));
}

#[test]
fn starts_with_a_key_package_and_passes_through_without_dave() {
    let mut dave = Dave::new(1, 2);
    assert!(dave.start(0).is_empty());
    assert!(
        matches!(
            dave.encrypt(rtp::Codec::Vp8, b"vp8"),
            Some(Cow::Borrowed(b"vp8"))
        ),
        "transport encryption only"
    );
    let marked = [&[0u8; 9][..], &[0xfa, 0xfa]].concat();
    assert_eq!(dave.decrypt(2, marked.clone()), Some(marked.clone()));
    let out = dave.start(1);
    assert!(matches!(
        out.as_slice(),
        [Out::Binary(Event::DaveMlsKeyPackage(_))]
    ));
    // No group yet, so frames still pass, and encrypted ones wait.
    assert!(matches!(
        dave.encrypt(rtp::Codec::Vp8, b"vp8"),
        Some(Cow::Borrowed(b"vp8"))
    ));
    assert_eq!(dave.decrypt(2, b"plain".to_vec()), Some(b"plain".to_vec()));
    assert_eq!(dave.decrypt(2, marked), None);
}

#[test]
fn reads_the_group_proposals_belong_to() {
    let group = 1_400_000_000_000_000_777u64;
    // version 1, a public message, the group id, then the rest.
    let message = [&[0, 1, 0, 1, 8][..], &group.to_be_bytes(), &[0; 40]].concat();
    let short = [&[message.len() as u8][..], &message].concat();
    assert_eq!(proposals_group(&short), Some(group));
    let long = [&[0x40, message.len() as u8][..], &message].concat();
    assert_eq!(proposals_group(&long), Some(group));
    assert_eq!(proposals_group(&long[..20]), None, "cut short");
    let welcome = [&[0, 1, 0, 3][..], &message[4..]].concat();
    assert_eq!(
        proposals_group(&[&[welcome.len() as u8][..], &welcome].concat()),
        None
    );
    assert_eq!(message_group(&message), Some(group), "a commit");
}

/// The voice server's side of DAVE: the external sender that proposes
/// people into groups.
struct Server {
    key: openmls_basic_credential::SignatureKeyPair,
}

impl Server {
    fn new() -> Self {
        let key = openmls_basic_credential::SignatureKeyPair::new(
            openmls::prelude::SignatureScheme::ECDSA_SECP256R1_SHA256,
        )
        .unwrap();
        Self { key }
    }

    /// What op 25 carries.
    fn external_sender(&self) -> Vec<u8> {
        use openmls::prelude::{BasicCredential, ExternalSender, tls_codec::Serialize};
        ExternalSender::new(
            self.key.public().to_vec().into(),
            BasicCredential::new(vec![0; 8]).into(),
        )
        .tls_serialize_detached()
        .unwrap()
    }

    /// What op 27 carries to add the owner of a key package to `group`.
    fn propose_add(&self, key_package: &[u8], group: u64) -> Vec<u8> {
        use openmls::prelude::{
            ExternalProposal, GroupEpoch, GroupId, KeyPackageIn, ProtocolVersion,
            SenderExtensionIndex,
            tls_codec::{Deserialize, Serialize, VLBytes},
        };
        use openmls_rust_crypto::OpenMlsRustCrypto;
        let provider = OpenMlsRustCrypto::default();
        let key_package = KeyPackageIn::tls_deserialize_exact(key_package)
            .unwrap()
            .validate(
                openmls::prelude::OpenMlsProvider::crypto(&provider),
                ProtocolVersion::Mls10,
            )
            .unwrap();
        let message = ExternalProposal::new_add::<OpenMlsRustCrypto>(
            key_package,
            GroupId::from_slice(&group.to_be_bytes()),
            GroupEpoch::from(0),
            &self.key,
            SenderExtensionIndex::new(0),
        )
        .unwrap()
        .tls_serialize_detached()
        .unwrap();
        VLBytes::new(message).tls_serialize_detached().unwrap()
    }
}

fn key_package(out: &[Out]) -> Vec<u8> {
    out.iter()
        .find_map(|out| match out {
            Out::Binary(Event::DaveMlsKeyPackage(package)) => Some(package.key_package.clone()),
            _ => None,
        })
        .expect("a key package")
}

/// A viewer guesses the wrong group, sends its key package, then learns
/// the group from the server's proposals while the streamer, already in
/// it, commits them. The welcome must still open.
#[test]
fn joins_a_stream_group_it_guessed_wrong() {
    use davey::DaveSession;
    let (streamer, viewer, group) = (10, 20, 77);
    let server = Server::new();
    let sender = serenity_voice_model::payload::DaveMlsExternalSender {
        external_sender: server.external_sender(),
    };

    let mut host = DaveSession::new(1.try_into().unwrap(), streamer, group, None).unwrap();
    host.set_external_sender(&sender.external_sender).unwrap();
    host.create_key_package().unwrap();

    let mut dave = Dave::new(viewer, 2);
    dave.recognise(streamer);
    let package = key_package(&dave.start(1));
    dave.handle(Event::from(sender));

    let proposals = server.propose_add(&package, group);
    let commit = host
        .process_proposals(ProposalsOperationType::APPEND, &proposals, None)
        .unwrap()
        .expect("the streamer commits the viewer's addition");
    // Discord sends the proposals to everyone; the viewer learns the
    // group from them and doesn't make a new key package.
    let out = dave.handle(Event::from(
        serenity_voice_model::payload::DaveMlsProposals {
            operation_type: DaveMlsProposalsOperationType::Append,
            proposals: proposals.clone(),
        },
    ));
    assert_eq!(dave.channel_id, group);
    assert!(
        !out.iter()
            .any(|out| matches!(out, Out::Binary(Event::DaveMlsKeyPackage(_)))),
        "{out:?}"
    );

    let out = dave.handle(Event::from(serenity_voice_model::payload::DaveMlsWelcome {
        transition_id: 4,
        welcome: commit.welcome.expect("a welcome for the viewer"),
    }));
    assert!(
        matches!(out.as_slice(), [Out::Json(Event::DaveTransitionReady(ready))] if ready.transition_id == 4),
        "{out:?}"
    );
    dave.handle(Event::from(
        serenity_voice_model::payload::DaveExecuteTransition { transition_id: 4 },
    ));
    assert!(dave.session.as_ref().unwrap().is_ready());

    // The server announces the commit to the streamer, who then sends
    // an encrypted H264 frame. Packetized, reassembled and decrypted, it
    // arrives as it was.
    assert!(host.process_commit(&commit.commit).unwrap());
    host.prepare_transition(0, 1).unwrap();
    assert!(host.is_ready());
    let idr: Vec<u8> = [0x65]
        .into_iter()
        .chain((0..3000u32).map(|index| (index % 251) as u8 + 1))
        .collect();
    let frame = [
        &[0, 0, 0, 1, 0x67, 0x42, 0xc0, 0x1f, 0x8c][..],
        &[0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80],
        &[0, 0, 0, 1],
        &idr,
    ]
    .concat();
    let sealed = host
        .encrypt(MediaType::VIDEO, Codec::H264, &frame)
        .unwrap()
        .into_owned();
    assert!(sealed.ends_with(&[0xfa, 0xfa]));
    let mut packetizer = rtp::Packetizer::new(9, rtp::Codec::H264);
    let mut assembler = rtp::Assembler::new(rtp::Codec::H264);
    let whole = packetizer
        .packets(&sealed, 0, false)
        .iter()
        .find_map(|packet| assembler.push(&rtp::parse(packet).unwrap()).frame)
        .expect("the frame, reassembled");
    assert_eq!(dave.decrypt(streamer, whole.data), Some(frame));

    // AV1: a temporal delimiter, which DAVE and the packetizer drop, a
    // sequence header and a frame OBU of 2500 bytes; DAVE leaves the
    // last OBU without its size, before the trailer.
    let tile: Vec<u8> = (0..2500u32).map(|index| (index % 251) as u8).collect();
    let frame = [
        &[0x12, 0][..],
        &[1 << 3 | 2, 11],
        &[7; 11],
        &[6 << 3 | 2, 0xc4, 0x13],
        &tile,
    ]
    .concat();
    let sealed = host
        .encrypt(MediaType::VIDEO, Codec::AV1, &frame)
        .unwrap()
        .into_owned();
    let mut packetizer = rtp::Packetizer::new(9, rtp::Codec::Av1);
    let mut assembler = rtp::Assembler::new(rtp::Codec::Av1);
    let whole = packetizer
        .packets(&sealed, 3000, true)
        .iter()
        .find_map(|packet| assembler.push(&rtp::parse(packet).unwrap()).frame)
        .expect("the frame, reassembled");
    let opened = dave.decrypt(streamer, whole.data).expect("decrypted");
    assert_eq!(rtp::obu_elements(&opened), rtp::obu_elements(&frame));
}

/// Someone already in a call commits Icebreak's addition, and the voice
/// server announces that commit before the welcome reaches Icebreak. Icebreak
/// must wait for the welcome rather than refuse the commit and start
/// over, then hear and be heard.
#[test]
fn waits_for_its_welcome_past_a_commit() {
    use davey::DaveSession;
    let (friend, me, channel) = (10, 20, 77);
    let server = Server::new();
    let sender = serenity_voice_model::payload::DaveMlsExternalSender {
        external_sender: server.external_sender(),
    };
    let mut other = DaveSession::new(1.try_into().unwrap(), friend, channel, None).unwrap();
    other.set_external_sender(&sender.external_sender).unwrap();
    other.create_key_package().unwrap();

    let mut dave = Dave::new(me, channel);
    dave.recognise(friend);
    let package = key_package(&dave.start(1));
    dave.handle(Event::from(sender));
    let commit = other
        .process_proposals(
            ProposalsOperationType::APPEND,
            &server.propose_add(&package, channel),
            None,
        )
        .unwrap()
        .expect("the friend commits Icebreak's addition");

    let out = dave.handle(Event::from(
        serenity_voice_model::payload::DaveMlsAnnounceCommitTransition {
            transition_id: 3,
            commit_message: commit.commit.clone(),
        },
    ));
    assert!(out.is_empty(), "no refusal, no new key package: {out:?}");
    let out = dave.handle(Event::from(serenity_voice_model::payload::DaveMlsWelcome {
        transition_id: 3,
        welcome: commit.welcome.expect("a welcome for Icebreak"),
    }));
    assert!(
        matches!(out.as_slice(), [Out::Json(Event::DaveTransitionReady(ready))] if ready.transition_id == 3),
        "{out:?}"
    );
    assert!(!dave.encrypting());
    dave.handle(Event::from(DaveExecuteTransition { transition_id: 99 }));
    assert!(!dave.encrypting());
    dave.handle(Event::from(DaveExecuteTransition { transition_id: 3 }));
    assert!(dave.encrypting());
    assert!(other.process_commit(&commit.commit).unwrap());
    other.prepare_transition(0, 1).unwrap();

    let sealed = other.encrypt_opus(b"friend's voice").unwrap().into_owned();
    assert_eq!(
        dave.decrypt_opus(friend, &sealed).map(Cow::into_owned),
        Some(b"friend's voice".to_vec())
    );
    assert_eq!(
        dave.decrypt_opus(friend, b"the server's voice"),
        None,
        "an unencrypted frame in an encrypted call"
    );
    let sealed = dave.encrypt_opus(b"my voice").unwrap();
    assert!(sealed.ends_with(&[0xfa, 0xfa]), "end-to-end encrypted");
    assert_eq!(
        other.decrypt(me, MediaType::AUDIO, &sealed).unwrap(),
        b"my voice"
    );

    // The friend leaves, and the voice server makes the group anew.
    dave.handle(Event::from(DavePrepareEpoch {
        protocol_version: 1,
        epoch: 1,
    }));
    dave.handle(Event::from(DavePrepareTransition {
        protocol_version: 1,
        transition_id: 0,
    }));
    assert!(!dave.encrypting());
    assert_eq!(dave.encrypt_opus(b"to nobody"), None, "nor in the clear");
    assert_eq!(dave.encrypt(rtp::Codec::Vp8, b"to nobody"), None);
    assert!(dave.keyless, "held, not failed");
}

#[test]
fn moves_to_the_proposed_group_keeping_its_key_package() {
    let mut dave = Dave::new(1, 2);
    dave.start(1);
    dave.handle(Event::from(
        serenity_voice_model::payload::DaveMlsExternalSender {
            external_sender: Server::new().external_sender(),
        },
    ));
    let message = [&[0, 1, 0, 1, 8][..], &77u64.to_be_bytes(), &[0; 40]].concat();
    let out = dave.handle(Event::from(
        serenity_voice_model::payload::DaveMlsProposals {
            operation_type: DaveMlsProposalsOperationType::Append,
            proposals: [&[message.len() as u8][..], &message].concat(),
        },
    ));
    let session = dave.session.as_ref().unwrap();
    assert_eq!(session.channel_id(), 77);
    assert!(
        session.group().is_some(),
        "a pending group under the new id"
    );
    assert!(out.is_empty(), "no new key package: {out:?}");
}

#[test]
fn follows_the_group_a_commit_names() {
    let mut dave = Dave::new(1, 2);
    dave.start(1);
    let commit = [&[0, 1, 0, 1, 8][..], &77u64.to_be_bytes(), &[0; 40]].concat();
    dave.handle(Event::from(
        serenity_voice_model::payload::DaveMlsAnnounceCommitTransition {
            transition_id: 3,
            commit_message: commit,
        },
    ));
    assert_eq!(dave.session.as_ref().unwrap().channel_id(), 77);
}

#[test]
fn is_alone_until_someone_else_connects() {
    let mut dave = Dave::new(1, 2);
    dave.recognise(1);
    assert!(dave.alone());
    dave.recognise(3);
    assert!(!dave.alone());
}

#[test]
fn answers_transitions() {
    let mut dave = Dave::new(1, 2);
    dave.start(1);
    let out = dave.handle(Event::from(DavePrepareTransition {
        protocol_version: 0,
        transition_id: 5,
    }));
    assert!(
        matches!(out.as_slice(), [Out::Json(Event::DaveTransitionReady(ready))] if ready.transition_id == 5)
    );
    dave.handle(Event::from(DaveExecuteTransition { transition_id: 5 }));
    assert_eq!(dave.version, 0);
}
