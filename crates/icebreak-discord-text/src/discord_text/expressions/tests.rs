use super::*;

#[test]
fn an_animated_png_has_actl_before_idat() {
    let chunk = |kind: &[u8], body: &[u8]| {
        let mut chunk = (body.len() as u32).to_be_bytes().to_vec();
        chunk.extend_from_slice(kind);
        chunk.extend_from_slice(body);
        chunk.extend_from_slice(&[0; 4]);
        chunk
    };
    let png = |chunks: &[Vec<u8>]| {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        for chunk in chunks {
            png.extend_from_slice(chunk);
        }
        png
    };
    let header = chunk(b"IHDR", &[0; 13]);
    let actl = chunk(b"acTL", &[0; 8]);
    let idat = chunk(b"IDAT", &[1, 2, 3]);
    assert!(animated_png(&png(&[
        header.clone(),
        actl.clone(),
        idat.clone()
    ])));
    assert!(!animated_png(&png(&[header.clone(), idat, actl])));
    assert!(!animated_png(&png(&[header])));
}
