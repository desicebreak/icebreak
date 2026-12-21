use super::*;

#[test]
fn packetizes_and_reassembles_vp9() {
    let mut packetizer = Packetizer::new(5, Codec::Vp9);
    let mut assembler = Assembler::new(Codec::Vp9);
    let keyframe: Vec<u8> = (0..3000).map(|index| index as u8).collect();
    let delta = vec![0x86; 1500];
    let mut frames = vec![];
    for (index, (frame, key)) in [(&keyframe, true), (&delta, false)].into_iter().enumerate() {
        for sent in packetizer.packets(frame, index as u32 * 3000, key) {
            let packet = parse(&sent).unwrap();
            assert_eq!((packet.ssrc, packet.payload_type), (5, VP9));
            frames.extend(assembler.push(&packet).frame);
        }
    }
    assert_eq!(frames.len(), 2);
    assert_eq!((frames[0].keyframe, &frames[0].data), (true, &keyframe));
    assert_eq!((frames[1].keyframe, &frames[1].data), (false, &delta));
}

/// RFC 9628's other fields: a picture's layer indices, its scalability
/// structure, and a second spatial layer, which a decoder of one frame a
/// picture leaves out.
#[test]
fn reads_vp9_layers_and_scalability_structures() {
    let mut assembler = Assembler::new(Codec::Vp9);
    // I with a 7-bit picture ID, L, B and V; layer 0 and TL0PICIDX; then a
    // structure of two spatial layers with their sizes, and a group of one
    // picture that refers back one.
    let mut first = vec![0x80 | 0x20 | 0x08 | 0x02, 0x05, 0x00, 0x07];
    first.extend_from_slice(&[0x20 | 0x10 | 0x08]);
    first.extend_from_slice(&[0x01, 0x40, 0x00, 0xb4, 0x02, 0x80, 0x01, 0x68]);
    first.extend_from_slice(&[0x01, 0x04, 0x01]);
    first.extend_from_slice(b"base");
    // The rest of layer 0's frame, E set.
    let second = [&[0x80 | 0x20 | 0x04, 0x05, 0x00, 0x07][..], b" layer"].concat();
    // Layer 1, its own frame in the same picture.
    let upper = [&[0x80 | 0x20 | 0x08 | 0x04, 0x05, 0x02, 0x07][..], b"upper"].concat();
    let mut frames = vec![];
    for (sequence, (payload, marker)) in [(&first, false), (&second, false), (&upper, true)]
        .into_iter()
        .enumerate()
    {
        let sent = packet(sequence as u16, 90, marker, payload);
        frames.extend(assembler.push(&parse(&sent).unwrap()).frame);
    }
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].data, b"base layer");
    assert!(frames[0].keyframe, "P is clear");

    // A structure cut short damages the frame.
    let cut = [0x80 | 0x08 | 0x04 | 0x02, 0x06, 0x30, 0x01];
    let sent = packet(3, 180, true, &cut);
    let pushed = assembler.push(&parse(&sent).unwrap());
    assert!(pushed.frame.is_none() && pushed.lost);
}
