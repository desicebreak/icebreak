//! Downloading a video in parts, and its volume.

use super::*;

/// What a served file was asked for: where each part starts and ends.
type Asked = Arc<std::sync::Mutex<Vec<(u64, Option<u64>)>>>;
/// A part of a served file, its chunks in memory.
type Served = std::future::Ready<
    Result<FilePart<futures_util::stream::Iter<std::vec::IntoIter<Result<Vec<u8>>>>>>,
>;

/// A file served in parts, as Discord's CDN serves them or, `ranged`
/// false, as a server that sends the whole file whatever it's asked.
/// Its parts come 64 KB at a time, and it records what it was asked.
fn served(
    file: Arc<Vec<u8>>,
    ranged: bool,
    asked: Asked,
) -> impl FnMut(u64, Option<u64>) -> Served {
    move |from, to| {
        asked.lock().unwrap().push((from, to));
        let start = if ranged { from } else { 0 };
        let end = to.filter(|_| ranged).unwrap_or(file.len() as u64);
        let chunks: Vec<_> = file[start as usize..end as usize]
            .chunks(64 << 10)
            .map(|chunk| Ok(chunk.to_vec()))
            .collect();
        std::future::ready(Ok(FilePart {
            start,
            size: Some(file.len() as u64),
            chunks: futures_util::stream::iter(chunks),
        }))
    }
}

/// Downloads `file` from `served`, the worker first waiting at `needs`,
/// and gives back what was asked for, what the worker heard and the
/// file as it ended up on disk.
async fn download(
    file: &Arc<Vec<u8>>,
    ranged: bool,
    needs: &[u64],
) -> (Vec<(u64, Option<u64>)>, Vec<Control>, Vec<u8>) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("video");
    let (tell, mut told) = mpsc::unbounded_channel();
    let (need, needed) = mpsc::unbounded_channel();
    for &at in needs {
        need.send(at).unwrap();
    }
    let mut download = Download {
        file: std::fs::File::create(&path).unwrap(),
        ranges: Ranges::default(),
        size: None,
        tell,
        told: None,
        told_at: Instant::now(),
    };
    let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
    let size = download
        .run(served(file.clone(), ranged, asked.clone()), needed)
        .await
        .unwrap();
    assert_eq!(size, file.len() as u64);
    drop(download);
    let mut controls = Vec::new();
    while let Ok(control) = told.try_recv() {
        controls.push(control);
    }
    let asked = asked.lock().unwrap().clone();
    (asked, controls, std::fs::read(&path).unwrap())
}

/// What the worker heard arrived, joined.
fn heard(controls: &[Control]) -> Ranges {
    let mut ranges = Ranges::default();
    for control in controls {
        if let Control::Arrived { from, to, .. } = control {
            ranges.add(*from, *to);
        }
    }
    ranges
}

fn file(size: usize) -> Arc<Vec<u8>> {
    Arc::new((0..size).map(|at| (at % 251) as u8).collect())
}

#[tokio::test]
async fn the_download_goes_where_the_worker_waits() {
    let file = file(8 << 20);
    let end = file.len() as u64;
    // An index at the end: its part comes next, then the rest.
    let index = end - 100_000;
    let (asked, controls, written) = download(&file, true, &[index]).await;
    assert_eq!(asked, [(0, None), (index, None), (0, Some(index))]);
    assert_eq!(written, *file);
    assert_eq!(heard(&controls).run(0), end, "the worker heard of it all");
    assert!(
        controls.iter().all(|control| matches!(
            control,
            Control::Arrived { size: Some(size), .. } if *size == end
        )),
        "with its size"
    );
    // The index arrived first.
    assert!(matches!(
        controls[0],
        Control::Arrived { from, to, .. } if (from, to) == (index, end)
    ));
}

#[tokio::test]
async fn a_dropped_connection_goes_on_where_it_stopped() {
    let file = file(1 << 20);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("video");
    let (tell, _told) = mpsc::unbounded_channel();
    let (_need, needed) = mpsc::unbounded_channel();
    let mut download = Download {
        file: std::fs::File::create(&path).unwrap(),
        ranges: Ranges::default(),
        size: None,
        tell,
        told: None,
        told_at: Instant::now(),
    };
    let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (log, served) = (asked.clone(), file.clone());
    let fetch = move |from: u64, _: Option<u64>| {
        let mut asked = log.lock().unwrap();
        asked.push(from);
        // The first two stop after 64 KB, before the size is known.
        let cut = asked.len() <= 2;
        let mut chunks: Vec<Result<Vec<u8>>> = served[from as usize..]
            .chunks(64 << 10)
            .map(|chunk| Ok(chunk.to_vec()))
            .collect();
        if cut {
            chunks.truncate(1);
            chunks.push(Err(icebreak_discord_api::api::Stalled.into()));
        }
        std::future::ready(Ok(FilePart {
            start: from,
            size: (!cut).then_some(served.len() as u64),
            chunks: futures_util::stream::iter(chunks),
        }))
    };
    let size = download.run(fetch, needed).await.unwrap();
    assert_eq!(size, file.len() as u64);
    assert_eq!(*asked.lock().unwrap(), [0, 64 << 10, 128 << 10]);
    assert_eq!(std::fs::read(&path).unwrap(), *file);
}

#[tokio::test]
async fn a_wait_close_ahead_waits_for_the_part_arriving() {
    let file = file(3 << 20);
    let (asked, _, written) = download(&file, true, &[NEAR / 2]).await;
    assert_eq!(asked, [(0, None)]);
    assert_eq!(written, *file);
}

#[tokio::test]
async fn a_server_without_ranges_sends_the_whole_file() {
    let file = file(8 << 20);
    let end = file.len() as u64;
    // Asked for the end, it sends it all, from the start.
    let (asked, controls, written) = download(&file, false, &[end - 100, 10]).await;
    assert_eq!(asked, [(0, None), (end - 100, None)]);
    assert_eq!(written, *file);
    assert_eq!(heard(&controls).run(0), end);
}

#[test]
fn the_volume_slider_turns_the_sound_and_zero_mutes_it() {
    let mut video = Video {
        room: "r".into(),
        item: "i".into(),
        index: 0,
        audio: false,
        frames: None,
        played_ms: None,
        duration_ms: None,
        size: None,
        loading: false,
        playing: true,
        ended: false,
        sound: true,
        muted: false,
        volume: 1.0,
        error: None,
    };
    assert_eq!(gain(&video), 1.0);
    turn(&mut video, 0.5);
    assert_eq!(gain(&video), 0.25, "half the travel sounds half as loud");
    turn(&mut video, 0.0);
    assert!(video.muted);
    assert_eq!(gain(&video), 0.0);
    video.muted = false;
    assert_eq!(gain(&video), 0.25, "unmuting brings back the level it had");
    turn(&mut video, 2.0);
    assert!(!video.muted);
    assert_eq!(gain(&video), 1.0, "it doesn't go past full");
}
