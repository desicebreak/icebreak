use super::*;

/// A `width` by `height` picture saved as `format` in a new directory.
fn saved(width: u32, height: u32, alpha: bool, format: ImageFormat) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let picture = if alpha {
        DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            width,
            height,
            image::Rgba([200, 100, 50, 128]),
        ))
    } else {
        DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            width,
            height,
            image::Rgb([200, 100, 50]),
        ))
    };
    picture
        .save_with_format(dir.path().join("picture"), format)
        .unwrap();
    dir
}

#[test]
fn a_picture_is_cropped_and_sized_as_discords_client_sends_it() {
    let dir = saved(3000, 1000, false, ImageFormat::Jpeg);
    let avatar = read_picture(&dir.path().join("picture"), ProfilePicture::Avatar).unwrap();
    assert_eq!(avatar.mime, "image/jpeg");
    let sent = image::load_from_memory(&avatar.data).unwrap();
    assert_eq!(
        sent.dimensions(),
        (1000, 1000),
        "the middle square, not enlarged"
    );
    assert_eq!(
        (avatar.preview.width, avatar.preview.height),
        AVATAR_PREVIEW
    );

    let banner = read_picture(&dir.path().join("picture"), ProfilePicture::Banner).unwrap();
    let sent = image::load_from_memory(&banner.data).unwrap();
    assert_eq!(
        sent.dimensions(),
        BANNER,
        "17 by 6, shrunk to Discord's largest"
    );
    assert_eq!(
        (banner.preview.width, banner.preview.height),
        BANNER_PREVIEW
    );

    let dir = saved(64, 64, true, ImageFormat::Png);
    let avatar = read_picture(&dir.path().join("picture"), ProfilePicture::Avatar).unwrap();
    assert_eq!(avatar.mime, "image/png", "transparency stays");
}

#[test]
fn what_isnt_a_picture_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.txt");
    std::fs::write(&path, "hello").unwrap();
    assert_eq!(
        read_picture(&path, ProfilePicture::Avatar).unwrap_err(),
        "notes.txt isn't a PNG, JPG, GIF or WebP picture."
    );
    assert!(read_picture(&dir.path().join("gone.png"), ProfilePicture::Avatar).is_err());
}

#[test]
fn a_change_goes_where_discords_client_sends_it() {
    let picture = PickedPicture {
        mime: "image/png",
        data: Arc::from(&b"png"[..]),
        preview: Arc::default(),
    };
    let change = ProfileChange {
        name: Some(String::new()),
        pronouns: Some("they/them".into()),
        avatar: Some(Some(picture)),
        banner: Some(None),
        ..Default::default()
    };
    let (member, profile) = server_bodies(&change);
    assert_eq!(
        member,
        serde_json::json!({"nick": "", "avatar": "data:image/png;base64,cG5n"})
    );
    assert_eq!(
        profile,
        serde_json::json!({"banner": null, "pronouns": "they/them"})
    );

    let change = ProfileChange {
        accent: Some(Some(0x5865f2)),
        bio: Some("Hi".into()),
        ..change
    };
    let (user, profile) = main_bodies(&change);
    assert_eq!(
        user,
        serde_json::json!({"global_name": "", "avatar": "data:image/png;base64,cG5n"})
    );
    assert_eq!(
        profile,
        serde_json::json!({"bio": "Hi", "pronouns": "they/them", "banner": null, "accent_color": 5_793_266})
    );
    let (_, profile) = main_bodies(&ProfileChange {
        accent: Some(None),
        ..Default::default()
    });
    assert_eq!(profile, serde_json::json!({"accent_color": null}));
}

/// Discord's editor sends the tag to its own endpoint: `primary_guild_id`
/// in `PATCH /users/@me` isn't what its Save does.
#[test]
fn a_server_tag_stays_out_of_the_user_and_profile_bodies() {
    for primary_server in [Some("9".to_owned()), None] {
        let (user, profile) = main_bodies(&ProfileChange {
            primary_server: Some(primary_server),
            ..Default::default()
        });
        assert_eq!(user, serde_json::json!({}));
        assert_eq!(profile, serde_json::json!({}));
    }
}

#[test]
fn a_theme_and_name_style_go_where_discords_editor_sends_them() {
    let (user, profile) = main_bodies(&ProfileChange {
        theme: Some(Some([0x112233, 0x445566])),
        name_style: Some(Some(icebreak_model::chat::NameStyle::new(
            4,
            2,
            &[0xff0000, 0x00ff00],
        ))),
        ..Default::default()
    });
    assert_eq!(
        user,
        serde_json::json!({"display_name_font_id": 4, "display_name_effect_id": 2, "display_name_colors": [0xff0000, 0x00ff00]})
    );
    assert_eq!(
        profile,
        serde_json::json!({"theme_colors": [0x112233, 0x445566]})
    );
    let (user, _) = main_bodies(&ProfileChange {
        name_style: Some(None),
        ..Default::default()
    });
    assert_eq!(
        user,
        serde_json::json!({"display_name_font_id": null, "display_name_effect_id": null, "display_name_colors": null})
    );
}
