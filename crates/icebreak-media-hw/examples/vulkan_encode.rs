//! Encodes a file of BGRA pictures through Vulkan Video, timing each, with any
//! of a stream's settings changed, for `testing/measure_vulkan_encode.py`.
//!
//! `vulkan_encode levels NODE CODEC [settings]` prints what the driver offers.
//! `vulkan_encode NODE CODEC WxH FPS KBPS IN.bgra OUT TIMES.csv [settings]`
//! writes the stream to OUT (AV1 with the temporal delimiters a file has) and
//! each picture's index, keyframe flag, bytes, microseconds to convert and
//! encode, and microseconds of those the encode took, to TIMES.csv.
//!
//! Settings: `level=N`, `ull`, `ll`, `desktop`, `nohint`, `vbr`, `cbr`,
//! `buffer=MS`, `initial=MS`, `minq=N` (AV1's quantizer floor), `key=N` (a keyframe at picture N, as a viewer
//! joining asks) and `pace` (a picture each 1/FPS, as a share sends them).

use std::{
    fs::File,
    io::{BufWriter, ErrorKind, Read as _, Write as _},
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, bail};
use icebreak_media_hw::{
    VideoCodec,
    frame::{DRM_FORMAT_XRGB8888, Shared},
    linux::{
        RenderNode, render_nodes,
        vulkan::{self, Settings, VulkanEncoder},
    },
};

struct Run {
    settings: Settings,
    keys: Vec<usize>,
    pace: bool,
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("levels") => {
            let [_, node, codec, rest @ ..] = args.as_slice() else {
                bail!("levels NODE CODEC [settings]");
            };
            let run = run(rest)?;
            for line in vulkan::offered(&node_at(node)?, codec_of(codec)?, run.settings)? {
                println!("{line}");
            }
            Ok(())
        }
        _ => encode(&args),
    }
}

fn encode(args: &[String]) -> Result<()> {
    let [
        node,
        codec,
        size,
        fps,
        kbps,
        input,
        output,
        times,
        rest @ ..,
    ] = args
    else {
        bail!("NODE CODEC WxH FPS KBPS IN.bgra OUT TIMES.csv [settings]");
    };
    let codec = codec_of(codec)?;
    let (width, height) = size.split_once('x').context("WxH")?;
    let (width, height): (u32, u32) = (width.parse()?, height.parse()?);
    let (fps, kbps): (u32, u32) = (fps.parse()?, kbps.parse()?);
    let run = run(rest)?;
    let mut encoder = VulkanEncoder::with_settings(
        &node_at(node)?,
        codec,
        (width, height),
        fps,
        kbps,
        run.settings,
    )?;
    let mut input = File::open(input)?;
    let mut output = BufWriter::new(File::create(output)?);
    let mut times = BufWriter::new(File::create(times)?);
    let mut bytes = vec![0; (width * height * 4) as usize];
    let mut out = Vec::new();
    let start = Instant::now();
    for index in 0.. {
        match input.read_exact(&mut bytes) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::UnexpectedEof => break,
            Err(error) => return Err(error.into()),
        }
        if run.pace {
            let due = start + Duration::from_secs(1) * index as u32 / fps;
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
        }
        encoder.load(&Shared {
            fourcc: DRM_FORMAT_XRGB8888,
            width,
            height,
            stride: width * 4,
            bytes: &bytes,
        })?;
        let began = Instant::now();
        let key = encoder.encode_loaded(run.keys.contains(&index), &mut out)?;
        let took = began.elapsed().as_micros();
        let encoded = encoder.since_converted().as_micros();
        if codec == VideoCodec::Av1 {
            output.write_all(&[0x12, 0])?;
        }
        output.write_all(&out)?;
        writeln!(
            times,
            "{index},{},{},{took},{encoded}",
            u8::from(key),
            out.len()
        )?;
    }
    output.flush()?;
    times.flush()?;
    Ok(())
}

fn run(args: &[String]) -> Result<Run> {
    let mut run = Run {
        settings: Settings::stream(),
        keys: Vec::new(),
        pace: false,
    };
    for arg in args {
        let settings = &mut run.settings;
        match arg.split_once('=') {
            Some(("level", value)) => settings.quality_level = value.parse()?,
            Some(("buffer", value)) => settings.buffer_ms = value.parse()?,
            Some(("initial", value)) => settings.initial_ms = value.parse()?,
            Some(("minq", value)) => settings.min_q_index = value.parse()?,
            Some(("key", value)) => run.keys.push(value.parse()?),
            None => match arg.as_str() {
                "ull" => settings.ultra_low_latency = true,
                "ll" => settings.ultra_low_latency = false,
                "desktop" => settings.desktop = true,
                "nohint" => settings.desktop = false,
                "vbr" => settings.vbr = true,
                "cbr" => settings.vbr = false,
                "pace" => run.pace = true,
                other => bail!("unknown setting {other}"),
            },
            Some(_) => bail!("unknown setting {arg}"),
        }
    }
    Ok(run)
}

fn codec_of(name: &str) -> Result<VideoCodec> {
    Ok(match name {
        "h264" => VideoCodec::H264,
        "h265" => VideoCodec::H265,
        "av1" => VideoCodec::Av1,
        other => bail!("{other}: h264, h265 or av1"),
    })
}

fn node_at(path: &str) -> Result<RenderNode> {
    render_nodes()
        .into_iter()
        .find(|node| node.path.as_os_str() == path)
        .with_context(|| format!("no render node {path}"))
}
