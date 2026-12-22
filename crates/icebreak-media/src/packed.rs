//! Packed RGBA frames and X11's BGRA rows into tightly packed I420.
use anyhow::{Result, ensure};

unsafe extern "C" {
    fn ABGRToI420(
        src: *const u8,
        stride: i32,
        y: *mut u8,
        ys: i32,
        u: *mut u8,
        us: i32,
        v: *mut u8,
        vs: i32,
        width: i32,
        height: i32,
    ) -> i32;
    fn ARGBToI420(
        src: *const u8,
        stride: i32,
        y: *mut u8,
        ys: i32,
        u: *mut u8,
        us: i32,
        v: *mut u8,
        vs: i32,
        width: i32,
        height: i32,
    ) -> i32;
}

fn lengths(width: u32, height: u32) -> (usize, usize) {
    let (w, h) = (width as usize, height as usize);
    (w * h, w.div_ceil(2) * h.div_ceil(2))
}

pub(crate) fn convert(
    src: &[u8],
    stride: u32,
    planes: &mut [u8],
    width: u32,
    height: u32,
    bgra: bool,
) -> Result<()> {
    let stride = i32::try_from(stride)?;
    let w = i32::try_from(width)?;
    let h = i32::try_from(height)?;
    ensure!(
        w > 0 && h > 0 && stride / 4 >= w,
        "invalid packed picture dimensions"
    );
    ensure!(
        src.len() / stride as usize >= height as usize,
        "short packed picture"
    );
    let (pixels, chroma) = lengths(width, height);
    ensure!(planes.len() >= pixels + 2 * chroma, "short I420 buffer");
    let (y, uv) = planes.split_at_mut(pixels);
    let (u, v) = uv.split_at_mut(chroma);
    let c = width.div_ceil(2) as i32;
    // libyuv names formats by their little-endian word order.
    let convert = if bgra { ARGBToI420 } else { ABGRToI420 };
    // SAFETY: each input row fits the stride. The disjoint output slices
    // hold all rows, rounding both chroma dimensions up for odd images.
    let status = unsafe {
        convert(
            src.as_ptr(),
            stride,
            y.as_mut_ptr(),
            w,
            u.as_mut_ptr(),
            c,
            v.as_mut_ptr(),
            c,
            w,
            h,
        )
    };
    ensure!(status == 0, "libyuv could not convert the picture");
    Ok(())
}

#[cfg(target_os = "linux")]
pub(crate) struct Planes {
    width: u32,
    height: u32,
    bytes: Vec<u8>,
}

#[cfg(target_os = "linux")]
impl Planes {
    pub(crate) fn from_bgra(src: &[u8], stride: u32, width: u32, height: u32) -> Result<Self> {
        ensure!(
            width > 0
                && width <= stride / 4
                && height > 0
                && src.len() / stride as usize >= height as usize,
            "invalid X11 picture"
        );
        let (pixels, chroma) = lengths(width, height);
        let mut bytes = vec![0; pixels + 2 * chroma];
        convert(src, stride, &mut bytes, width, height, true)?;
        Ok(Self {
            width,
            height,
            bytes,
        })
    }

    pub(crate) fn view(&self) -> icebreak_model::picture::I420<'_> {
        let (width, height) = (self.width, self.height);
        let (pixels, chroma) = lengths(width, height);
        let (y, uv) = self.bytes.split_at(pixels);
        let (u, v) = uv.split_at(chroma);
        icebreak_model::picture::I420 {
            width,
            height,
            y,
            u,
            v,
            strides: [width, width.div_ceil(2), width.div_ceil(2)],
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    #[test]
    fn padded_odd_x11_rows_and_rgba_frames_produce_the_same_red() {
        let mut row = [0, 0, 255, 255].repeat(3);
        row.extend([9; 4]);
        let frame = Planes::from_bgra(&row.repeat(3), 16, 3, 3).unwrap();
        let mut planes = [0; 17];
        convert(&[255, 0, 0, 255].repeat(9), 12, &mut planes, 3, 3, false).unwrap();
        assert_eq!(frame.bytes, planes);
        let mut rgba = [0; 36];
        frame.view().to_rgba(&mut Vec::new(), &mut rgba, 3, 3);
        assert!(
            rgba.as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[0] > 250 && p[1] < 4 && p[2] < 4)
        );
        assert!(Planes::from_bgra(&row, 16, 3, 3).is_err());
        assert!(convert(&[0; 36], 12, &mut planes[..16], 3, 3, false).is_err());
    }
}
