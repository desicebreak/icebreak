use super::*;
use super::{
    ahead::{Ahead, is_own_thumbnail, names_video},
    favorites::favorite_key,
    pictures::{THUMBNAIL_TURNS, make_thumbnail},
};

#[tokio::test]
async fn a_cancelled_favourite_discards_its_download_before_encoding() {
    let folder = tempfile::tempdir().unwrap();
    let download = folder.path().join("tile.download");
    std::fs::write(&download, noisy_gif(2)).unwrap();
    let (cancel, mut cancelled) = watch::channel(false);
    let busy = THUMBNAIL_TURNS.acquire_many(2).await.unwrap();
    let make = make_thumbnail("cancelled", download.clone(), 32, &mut cancelled);
    tokio::pin!(make);
    assert!(futures_util::poll!(&mut make).is_pending());
    cancel.send_replace(true);
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(5), make)
            .await
            .expect("cancellation does not wait for an encoder")
            .is_none()
    );
    assert!(!download.exists());
    drop(busy);
}

/// A GIF of noise, which compresses badly, so `frames` frames make a
/// large file.
fn noisy_gif(frames: u32) -> Vec<u8> {
    let mut seed = 7u32;
    let mut data = Vec::new();
    {
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut data);
        for _ in 0..frames {
            let picture = image::RgbaImage::from_fn(64, 48, |_, _| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let [r, g, b, _] = seed.to_le_bytes();
                image::Rgba([r, g, b, 255])
            });
            encoder
                .encode_frame(image::Frame::from_parts(
                    picture,
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(80, 1),
                ))
                .unwrap();
        }
    }
    data
}

#[test]
fn stars_moving_pictures_by_the_address_discords_client_keeps_them_by() {
    // A favourite saved under a direct link to the file, sent from the
    // favourites: Discord unfurls it into an image embed of the link.
    let link = "https://static.klipy.com/ii/wave.webp";
    let message = icebreak_discord_proto::message::parse(&serde_json::json!({
        "id": "1", "channel_id": "2", "content": link,
        "author": {"id": "3", "username": "alice"},
        "timestamp": "2026-10-15T10:00:00+00:00",
        "attachments": [
            {"id": "4", "filename": "spin.webp", "size": 1000, "width": 220, "height": 220,
             "url": "https://cdn.discordapp.com/attachments/2/4/spin.webp?ex=1&is=2&hm=3&",
             "proxy_url": "https://media.discordapp.net/attachments/2/4/spin.webp?ex=1&is=2&hm=3&",
             "content_type": "image/webp", "flags": 32},
            {"id": "5", "filename": "still.png", "size": 1000, "width": 64, "height": 64,
             "url": "https://cdn.discordapp.com/attachments/2/5/still.png",
             "proxy_url": "https://media.discordapp.net/attachments/2/5/still.png",
             "content_type": "image/png"},
        ],
        "embeds": [{
            "type": "image", "url": link,
            "thumbnail": {
                "url": link,
                "proxy_url": "https://images-ext-1.discordapp.net/external/x/https/static.klipy.com/ii/wave.webp",
                "width": 220, "height": 165, "content_type": "image/webp",
                "placeholder": "", "placeholder_version": 1, "flags": 32,
            },
        }],
    }))
    .unwrap();
    let stars: Vec<_> = message
        .attachments
        .iter()
        .map(|attachment| favorite_gif(attachment).map(|gif| gif.url))
        .collect();
    assert_eq!(
        stars,
        [
            // An animated WebP, by its address without the signature.
            Some("https://cdn.discordapp.com/attachments/2/4/spin.webp".to_owned()),
            // A still picture has no star.
            None,
            Some(link.to_owned()),
        ]
    );
    let linked = favorite_gif(&message.attachments[2]).unwrap();
    assert!(
        linked
            .src
            .starts_with("https://images-ext-1.discordapp.net/external/")
    );
    assert_eq!((linked.width, linked.height), (220, 165));

    // Only Discord's own files lose their query.
    assert_eq!(
        favorite_key("https://media.discordapp.net/ephemeral-attachments/1/2/a.gif?ex=1&width=40"),
        "https://media.discordapp.net/ephemeral-attachments/1/2/a.gif?width=40"
    );
    assert_eq!(
        favorite_key("https://cdn-2.discordapp.com/attachments/1/2/a.gif?hm=3"),
        "https://cdn-2.discordapp.com/attachments/1/2/a.gif"
    );
    for kept in [
        "https://example.com/attachments/a.gif?ex=1",
        "https://cdn.discordapp.com/emojis/1.gif?ex=1",
        "https://notcdn.discordapp.com/attachments/1/2/a.gif?ex=1",
    ] {
        assert_eq!(favorite_key(kept), kept);
    }
}

#[test]
fn keeps_a_favourites_thumbnail_as_vp9_unless_small() {
    let directory = tempfile::tempdir().unwrap();
    icebreak_discord_api::cache::keep_in(directory.path().to_path_buf());
    let download = |url: &str, data: &[u8]| {
        let (path, mut file) = icebreak_discord_api::cache::gif_download(url).unwrap();
        std::io::Write::write_all(&mut file, data).unwrap();
        path
    };

    // A large GIF becomes a WebM at the tiles' width, its frames timed
    // as they were.
    let large = noisy_gif(100);
    assert!(large.len() as u64 > KEPT_AS_IS);
    let url = "https://media.tenor.com/abc/large.gif";
    let kept = thumbnail(url, &download(url, &large), 32).unwrap();
    assert_eq!(
        icebreak_discord_api::cache::kept_gif(url),
        Some(kept.clone())
    );
    let webm = std::fs::read(&kept).unwrap();
    assert!(icebreak_media::video::is_video(&webm) && webm.len() < large.len() / 4);
    let picture = icebreak_media::decoders::decode_picture_at(&kept, 32, 128).unwrap();
    assert_eq!((picture.width, picture.height), (32, 24));
    assert_eq!(picture.animation.as_ref().unwrap().delays, [80; 100]);
    assert_eq!(picture.frames().count(), 100);

    // A small one stays as it is.
    let small = noisy_gif(2);
    assert!(small.len() as u64 <= KEPT_AS_IS);
    let url = "https://media.tenor.com/abc/small.gif";
    let kept = thumbnail(url, &download(url, &small), 32).unwrap();
    assert_eq!(std::fs::read(kept).unwrap(), small);

    // Only what needs no encoding is fetched ahead.
    let (mp4, mut file) = icebreak_discord_api::cache::gif_download("video").unwrap();
    let start = [0, 0, 0, 24, b'f', b't', b'y', b'p'];
    std::io::Write::write_all(&mut file, &start).unwrap();
    assert!(is_own_thumbnail(&mp4, KEPT_AS_IS + 1));
    let large_file = download("large", &large);
    assert!(!is_own_thumbnail(&large_file, large.len() as u64));
    assert!(is_own_thumbnail(&large_file, KEPT_AS_IS));
}

#[test]
fn tells_why_a_download_gave_up() {
    use icebreak_discord_api::api::TooLarge;
    assert_eq!(NoDownload::of(&TooLarge.into()), NoDownload::TooLarge);
    assert_eq!(NoDownload::of(&anyhow::anyhow!("gone")), NoDownload::Failed);
}

#[test]
fn knows_a_video_by_its_address() {
    assert!(names_video(
        "https://images-ext-1.discordapp.net/external/a/https/media.tenor.com/b/c.mp4"
    ));
    assert!(names_video(
        "https://media.discordapp.net/a/b.webm?ex=1&is=2"
    ));
    assert!(!names_video(
        "https://media.discordapp.net/a/b.gif?name=c.mp4"
    ));
    assert!(!names_video("https://static.klipy.com/a.webp"));
}

#[test]
fn counts_what_a_start_fetched_ahead() {
    let mut ahead = FetchedAhead::default();
    ahead.count(Ahead::Fetched(10));
    ahead.count(Ahead::Fetched(5));
    ahead.count(Ahead::LeftForTile);
    ahead.count(Ahead::AlreadyKept);
    ahead.count(Ahead::Skipped);
    ahead.count(Ahead::Gone);
    ahead.count(Ahead::RateLimited);
    ahead.count(Ahead::Failed);
    assert_eq!((ahead.fetched, ahead.bytes), (2, 15));
    assert_eq!((ahead.skipped, ahead.gone), (1, 1));
    assert_eq!(
        (
            ahead.already_kept,
            ahead.left_for_tiles,
            ahead.rate_limited,
            ahead.failed
        ),
        (1, 1, 1, 1)
    );
}
