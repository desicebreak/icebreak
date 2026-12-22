//! The shared memory anywhere Windows runs, and decoding where there is a
//! Direct3D 11 video device: a test that found none says it was skipped.

use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory4};

use super::*;
use crate::{
    Capabilities, Direction, GpuFrame, HwDecoder, VideoCodec,
    color::Transfer,
    fixtures::{recording, ten_bit_recording, units},
    frame::Orientation,
};

/// Each adapter with a Direct3D 11 video device, and what it decodes.
fn decoders() -> Vec<(Device, Capabilities)> {
    // SAFETY: makes a factory and lists its adapters.
    let factory: IDXGIFactory4 = match unsafe { CreateDXGIFactory1() } {
        Ok(factory) => factory,
        // As under Wine with no display.
        Err(error) => {
            eprintln!("no DXGI factory: {error}");
            return vec![];
        }
    };
    let mut found = vec![];
    // SAFETY: as above; the list ends in an error.
    for adapter in (0..).map_while(|at| unsafe { factory.EnumAdapters1(at) }.ok()) {
        // SAFETY: a live adapter.
        let luid = unsafe { adapter.GetDesc1() }.unwrap().AdapterLuid;
        let probed = Device::on((luid.HighPart, luid.LowPart))
            .and_then(|device| Ok((probe(&device)?, device)));
        match probed {
            Ok((capabilities, device)) if !capabilities.declared().is_empty() => {
                eprintln!("{}: {capabilities:?}", device.name());
                found.push((device, capabilities));
            }
            Ok((_, device)) => eprintln!("{}: decodes nothing", device.name()),
            Err(error) => eprintln!("an adapter without video: {error:#}"),
        }
    }
    found
}

#[test]
fn the_worker_and_the_window_share_the_memory() {
    let receiver = Receiver::new().unwrap();
    let sender = Sender::open(receiver.name()).unwrap();
    assert_eq!(sender.adapter(), None);
    receiver.set_adapter((1, 2));
    assert_eq!(sender.adapter(), Some((1, 2)));
    assert!(receiver.take().is_none());
    assert!(!sender.unseen());
    assert!(Sender::open("Local\\icebreak-pictures-none").is_err());
    assert_ne!(Receiver::new().unwrap().name(), receiver.name());
}

/// Each recording through the GPU into a shared texture the window's side
/// takes, with its size and colours.
#[test]
fn decodes_into_textures_the_window_takes() {
    let decoders = decoders();
    if decoders.is_empty() {
        eprintln!("skipped: no Direct3D 11 video device decodes here");
    }
    let cases = [
        (VideoCodec::H264, None, Transfer::Bt709, false),
        (VideoCodec::H265, None, Transfer::Bt709, false),
        (VideoCodec::Av1, None, Transfer::Bt709, false),
        (
            VideoCodec::H265,
            Some("stream-h265-pq.h265"),
            Transfer::Pq,
            true,
        ),
        (
            VideoCodec::Av1,
            Some("stream-av1-pq.obu"),
            Transfer::Pq,
            true,
        ),
    ];
    for (device, capabilities) in &decoders {
        for (codec, file, transfer, ten_bit) in cases {
            if !capabilities.has(codec, Direction::Decode)
                || ten_bit && !capabilities.ten_bit.contains(&codec)
            {
                eprintln!(
                    "skipped: {codec:?}, ten bit {ten_bit}, on {}",
                    device.name()
                );
                continue;
            }
            let file = file.map_or_else(|| recording(codec), ten_bit_recording);
            let receiver = Receiver::new().unwrap();
            let mut sender = Sender::open(receiver.name()).unwrap();
            let mut decoder = D3d11Decoder::new(device, codec).unwrap();
            let (units, mut taken) = (units(codec, &file), 0);
            for unit in &units {
                let Some(decoded) = decoder.decode(unit, Orientation::default()).unwrap() else {
                    continue;
                };
                let GpuFrame::D3d11(frame) = decoded.frame;
                assert!(sender.send(device, &frame).unwrap());
                let picture = receiver.take().expect("a picture was sent");
                let described = picture.described;
                assert_eq!((described.width, described.height), (320, 180));
                assert_eq!(described.ten_bit, ten_bit);
                assert_eq!(described.color.transfer, transfer);
                taken += 1;
            }
            eprintln!("{}: {taken} {codec:?} pictures", decoder.engine());
            assert_eq!(taken, units.len());
            assert!(!sender.unseen(), "the window took them all");
        }
    }
}

/// A stream of a kind the GPU doesn't decode says so, and decodes nothing on
/// the CPU instead.
#[test]
fn refuses_what_the_gpu_does_not_decode() {
    let mut tried = false;
    for (device, capabilities) in decoders() {
        if !capabilities.has(VideoCodec::H264, Direction::Decode) {
            continue;
        }
        tried = true;
        let file = ten_bit_recording("stream-h264-10bit.h264");
        let mut decoder = D3d11Decoder::new(&device, VideoCodec::H264).unwrap();
        let error = decoder
            .decode(units(VideoCodec::H264, &file)[0], Orientation::default())
            .unwrap_err();
        assert!(error.downcast_ref::<Unsupported>().is_some(), "{error:#}");
    }
    if !tried {
        eprintln!("skipped: no Direct3D 11 video device decodes H264 here");
    }
}
