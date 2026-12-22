//! What an adapter decodes through Direct3D 11: the profiles its driver
//! lists, each with a decoder configuration for the textures the window
//! shows.

use anyhow::{Context, Result};
use windows::{
    Win32::Graphics::{
        Direct3D11::{
            D3D11_DECODER_PROFILE_AV1_VLD_PROFILE0, D3D11_DECODER_PROFILE_H264_VLD_NOFGT,
            D3D11_DECODER_PROFILE_HEVC_VLD_MAIN, D3D11_DECODER_PROFILE_HEVC_VLD_MAIN10,
            D3D11_VIDEO_DECODER_DESC, ID3D11VideoDevice,
        },
        Dxgi::Common::{DXGI_FORMAT_NV12, DXGI_FORMAT_P010},
    },
    core::{GUID, Interface},
};

use super::Device;
use crate::{Capabilities, VideoCodec};

/// What `device` decodes: H264 and H265, and AV1, at 8 bits and at 10.
pub fn probe(device: &Device) -> Result<Capabilities> {
    let video: ID3D11VideoDevice = device
        .device
        .cast()
        .context("the graphics driver has no video decoding")?;
    // SAFETY: reads the driver's list.
    let profiles: Vec<GUID> = (0..unsafe { video.GetVideoDecoderProfileCount() })
        // SAFETY: within the count.
        .filter_map(|index| unsafe { video.GetVideoDecoderProfile(index) }.ok())
        .collect();
    let decodes = |codec, ten_bit| {
        let profile = match (codec, ten_bit) {
            (VideoCodec::H264, false) => D3D11_DECODER_PROFILE_H264_VLD_NOFGT,
            (VideoCodec::H265, false) => D3D11_DECODER_PROFILE_HEVC_VLD_MAIN,
            (VideoCodec::H265, true) => D3D11_DECODER_PROFILE_HEVC_VLD_MAIN10,
            // AV1's main profile holds both depths.
            (VideoCodec::Av1, _) => D3D11_DECODER_PROFILE_AV1_VLD_PROFILE0,
            _ => return false,
        };
        let format = if ten_bit {
            DXGI_FORMAT_P010
        } else {
            DXGI_FORMAT_NV12
        };
        if !profiles.contains(&profile) {
            return false;
        }
        let stream = D3D11_VIDEO_DECODER_DESC {
            Guid: profile,
            SampleWidth: 1920,
            SampleHeight: 1080,
            OutputFormat: format,
        };
        // SAFETY: queries a listed profile with a whole description.
        unsafe {
            video
                .CheckVideoDecoderFormat(&profile, format)
                .is_ok_and(|fits| fits.as_bool())
                && video
                    .GetVideoDecoderConfigCount(&stream)
                    .is_ok_and(|configs| configs > 0)
        }
    };
    Ok(Capabilities::decoding(
        device.name().to_owned(),
        &[VideoCodec::Av1, VideoCodec::H265, VideoCodec::H264],
        decodes,
    ))
}
