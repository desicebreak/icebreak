//! MP4 and MOV, through `re_mp4`.

use std::io::{BufRead, Read, Seek, SeekFrom};

use anyhow::{Context, Result, ensure};
use icebreak_media_hw::{VideoCodec, android_color::Described};
use mp4_atom::{Atom as _, Codec, Header, Moov, ReadAtom as _, ReadFrom as _};
use re_mp4::{Mp4, StsdBoxContent, Track};

use super::{
    AudioTrack, Demux, LARGEST_PACKET, Packet, START_CODE, Tracks, VideoTrack, start_codes,
};

/// Where one frame is in the file.
struct Sample {
    offset: u64,
    size: u64,
    time_us: i64,
    key: bool,
}

/// One track's frames, and the next to read.
#[derive(Default)]
struct Stream {
    samples: Vec<Sample>,
    next: usize,
    /// The bytes of each NAL unit's length, for H264 and H265.
    length: Option<usize>,
}

impl Stream {
    fn new(track: &Track, length: Option<usize>) -> Result<Self> {
        let scale = i128::from(track.timescale);
        ensure!(scale > 0, "a track has no timescale");
        let mut samples = Vec::with_capacity(track.samples.len());
        for sample in &track.samples {
            ensure!(sample.size <= LARGEST_PACKET, "a frame is too large");
            let time_us = i128::from(sample.composition_timestamp) * 1_000_000 / scale;
            samples.push(Sample {
                offset: sample.offset,
                size: sample.size,
                time_us: i64::try_from(time_us)?,
                key: sample.is_sync,
            });
        }
        Ok(Self {
            samples,
            next: 0,
            length,
        })
    }

    fn upcoming(&self) -> Option<&Sample> {
        self.samples.get(self.next)
    }

    fn largest(&self) -> usize {
        let largest = self.samples.iter().map(|sample| sample.size).max();
        largest.and_then(|size| size.try_into().ok()).unwrap_or(0)
    }

    /// Its last frame's time.
    fn end_us(&self) -> Option<i64> {
        self.samples.iter().map(|sample| sample.time_us).max()
    }
}

struct File<R> {
    reader: R,
    video: Stream,
    audio: Stream,
}

pub(super) fn open<R: BufRead + Seek + 'static>(
    mut reader: R,
    size: u64,
) -> Result<(Box<dyn Demux>, Tracks)> {
    let mp4 = Mp4::read(&mut reader, size).context("could not read the MP4")?;
    let mut video = None;
    let mut audio = None;
    for track in mp4.tracks().values() {
        if video.is_none() {
            video = video_track(&mp4, track)?;
        }
        if audio.is_none() {
            audio = audio_track(&mp4, track)?;
        }
    }
    // `re_mp4` doesn't know Opus; its frames are listed all the same.
    if audio.is_none() {
        let opus = mp4.tracks().values().find(|track| {
            matches!(
                &track.trak(&mp4).mdia.minf.stbl.stsd.contents,
                StsdBoxContent::Unknown(kind) if kind.value == *b"Opus"
            )
        });
        if let Some(track) = opus
            && let Some(sound) = opus_track(&mut reader, track.track_id)
        {
            audio = Some((sound, Stream::new(track, None)?));
        }
    }
    let (video, pictures) = video.unzip();
    let (audio, sound) = audio.unzip();
    let pictures = pictures.unwrap_or_default();
    let sound = sound.unwrap_or_default();
    // A fragmented file's header often says no length; the frames do.
    let end = pictures.end_us().max(sound.end_us());
    let tracks = Tracks {
        duration_ms: end.and_then(|end| u64::try_from(end / 1000).ok()),
        video,
        audio,
    };
    let file = File {
        reader,
        video: pictures,
        audio: sound,
    };
    Ok((Box::new(file), tracks))
}

fn video_track(mp4: &Mp4, track: &Track) -> Result<Option<(VideoTrack, Stream)>> {
    let trak = track.trak(mp4);
    let whole = || track.raw_codec_config(mp4).into_iter().collect::<Vec<_>>();
    let (codec, width, height, config, length) = match &trak.mdia.minf.stbl.stsd.contents {
        StsdBoxContent::Avc1(avc) => {
            // The SPSs in one buffer and the PPSs in the next.
            let sets = |sets: &mut dyn Iterator<Item = &[u8]>| {
                sets.flat_map(|set| START_CODE.iter().chain(set).copied())
                    .collect::<Vec<u8>>()
            };
            let spss = &avc.avcc.sequence_parameter_sets;
            let ppss = &avc.avcc.picture_parameter_sets;
            (
                VideoCodec::H264,
                avc.width,
                avc.height,
                vec![
                    sets(&mut spss.iter().map(|set| &set.bytes[..])),
                    sets(&mut ppss.iter().map(|set| &set.bytes[..])),
                ],
                Some(usize::from(avc.avcc.length_size_minus_one) + 1),
            )
        }
        StsdBoxContent::Hvc1(hevc) | StsdBoxContent::Hev1(hevc) => {
            let sets = hevc
                .hvcc
                .arrays
                .iter()
                .flat_map(|array| &array.nalus)
                .flat_map(|nalu| START_CODE.iter().chain(&nalu.data).copied())
                .collect();
            (
                VideoCodec::H265,
                hevc.width,
                hevc.height,
                vec![sets],
                Some(usize::from(hevc.hvcc.length_size_minus_one) + 1),
            )
        }
        StsdBoxContent::Av01(av1) => (VideoCodec::Av1, av1.width, av1.height, whole(), None),
        StsdBoxContent::Vp08(vp8) => (VideoCodec::Vp8, vp8.width, vp8.height, Vec::new(), None),
        StsdBoxContent::Vp09(vp9) => (VideoCodec::Vp9, vp9.width, vp9.height, Vec::new(), None),
        _ => return Ok(None),
    };
    let stream = Stream::new(track, length)?;
    let matrix = &trak.tkhd.matrix;
    Ok(Some((
        VideoTrack {
            codec,
            width: u32::from(width),
            height: u32::from(height),
            config,
            color: Described::default(),
            turns: turns([matrix.a, matrix.b, matrix.c, matrix.d]),
            largest: stream.largest(),
        },
        stream,
    )))
}

/// The quarter turns clockwise a track's display matrix asks for.
fn turns(matrix: [i32; 4]) -> u8 {
    match matrix.map(i32::signum) {
        [0, 1, -1, 0] => 1,
        [-1, 0, 0, -1] => 2,
        [0, -1, 1, 0] => 3,
        _ => 0,
    }
}

fn audio_track(mp4: &Mp4, track: &Track) -> Result<Option<(AudioTrack, Stream)>> {
    let trak = track.trak(mp4);
    let described = match &trak.mdia.minf.stbl.stsd.contents {
        StsdBoxContent::Mp4a(mp4a) => {
            let Some(esds) = &mp4a.esds else {
                return Ok(None);
            };
            let config = &esds.es_desc.dec_config;
            let rate = u32::from(mp4a.samplerate.value());
            match config.object_type_indication {
                // MPEG-4 and MPEG-2 AAC.
                0x40 | 0x66..=0x68 => {
                    let specific = &config.dec_specific;
                    let (kind, index, channels) =
                        (specific.profile, specific.freq_index, specific.chan_conf);
                    // A rate spelled out, or a kind past AAC's own, needs
                    // more than these say.
                    if kind == 0 || kind >= 31 || index >= 15 {
                        return Ok(None);
                    }
                    // Its AudioSpecificConfig: kind, rate and channels.
                    let asc = vec![kind << 3 | index >> 1, (index & 1) << 7 | channels << 3];
                    ("audio/mp4a-latm", rate, mp4a.channelcount, vec![asc])
                }
                // MP3.
                0x69 | 0x6b => ("audio/mpeg", rate, mp4a.channelcount, Vec::new()),
                _ => return Ok(None),
            }
        }
        _ => return Ok(None),
    };
    let (mime, rate, channels, config) = described;
    let audio = AudioTrack {
        mime,
        rate,
        channels,
        config,
    };
    Ok(Some((audio, Stream::new(track, None)?)))
}

/// An Opus track's header, which `mp4-atom` reads where `re_mp4` doesn't: the
/// file's `dOps`, as the `OpusHead` the decoder takes.
fn opus_track(reader: &mut (impl Read + Seek), track_id: u32) -> Option<AudioTrack> {
    reader.seek(SeekFrom::Start(0)).ok()?;
    let moov = loop {
        let header = Header::read_from(reader).ok()?;
        if header.kind == Moov::KIND {
            break Moov::read_atom(&header, reader).ok()?;
        }
        reader
            .seek_relative(i64::try_from(header.size?).ok()?)
            .ok()?;
    };
    let trak = moov
        .trak
        .iter()
        .find(|trak| trak.tkhd.track_id == track_id)?;
    let dops = trak
        .mdia
        .minf
        .stbl
        .stsd
        .codecs
        .iter()
        .find_map(|codec| match codec {
            Codec::Opus(opus) => Some(&opus.dops),
            _ => None,
        })?;
    let mut head = b"OpusHead\x01".to_vec();
    head.push(dops.output_channel_count);
    head.extend_from_slice(&dops.pre_skip.to_le_bytes());
    head.extend_from_slice(&dops.input_sample_rate.to_le_bytes());
    head.extend_from_slice(&dops.output_gain.to_le_bytes());
    match &dops.channel_mapping {
        None => head.push(0),
        Some(map) => {
            head.extend_from_slice(&[map.family, map.stream_count, map.coupled_count]);
            head.extend_from_slice(&map.channel_mapping);
        }
    }
    // The samples to drop, and to decode ahead of a seek, in nanoseconds.
    let delay = u64::from(dops.pre_skip) * 1_000_000_000 / 48_000;
    Some(AudioTrack {
        mime: "audio/opus",
        rate: 48_000,
        channels: u16::from(dops.output_channel_count),
        config: vec![
            head,
            delay.to_le_bytes().to_vec(),
            80_000_000u64.to_le_bytes().to_vec(),
        ],
    })
}

impl<R: BufRead + Seek> Demux for File<R> {
    fn next(&mut self) -> Result<Option<Packet>> {
        // Whichever track's frame comes first in the file, so a download is
        // read in the order it arrives.
        let video = match (self.video.upcoming(), self.audio.upcoming()) {
            (Some(video), Some(audio)) => video.offset <= audio.offset,
            (video, _) => video.is_some(),
        };
        let stream = if video {
            &mut self.video
        } else {
            &mut self.audio
        };
        let Some(sample) = stream.upcoming() else {
            return Ok(None);
        };
        let at = i64::try_from(self.reader.stream_position()?)?;
        let ahead = i64::try_from(sample.offset)? - at;
        if ahead != 0 {
            self.reader.seek_relative(ahead)?;
        }
        let mut data = Vec::with_capacity(sample.size.try_into()?);
        (&mut self.reader)
            .take(sample.size)
            .read_to_end(&mut data)?;
        ensure!(
            data.len() as u64 == sample.size,
            "the file ends inside a frame"
        );
        let time_us = sample.time_us;
        stream.next += 1;
        if let Some(length) = stream.length {
            data = start_codes(data, length)?;
        }
        Ok(Some(Packet {
            video,
            time_us,
            data,
        }))
    }

    fn seek(&mut self, time_ms: u64) -> Result<()> {
        let target = i64::try_from(time_ms)?.saturating_mul(1000);
        let key = self
            .video
            .samples
            .iter()
            .enumerate()
            .filter(|(_, sample)| sample.key && sample.time_us <= target)
            .max_by_key(|(_, sample)| sample.time_us);
        let (next, from) = key.map_or((0, target), |(next, sample)| (next, sample.time_us));
        self.video.next = next;
        // Sound starts a little early, for its decoder to settle.
        let from = from.min(target) - 100_000;
        self.audio.next = self
            .audio
            .samples
            .partition_point(|sample| sample.time_us < from);
        Ok(())
    }
}
