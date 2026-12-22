use super::*;

#[cfg(not(target_os = "linux"))]
pub(super) fn i420(picture: &I420Buffer) -> I420<'_> {
    let (y, u, v) = picture.data();
    let (y_stride, u_stride, v_stride) = picture.strides();
    I420 {
        width: picture.width(),
        height: picture.height(),
        y,
        u,
        v,
        strides: [y_stride, u_stride, v_stride],
    }
}

/// Takes one thumbnail per display or window. Unavailable sources are skipped
/// so a closed or minimized window does not prevent the remaining previews.
pub(super) fn glance(
    screens: &[u64],
    windows: &[u64],
    max_width: u32,
    max_height: u32,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) {
    let mut scratch = Vec::new();
    for (id, window) in screens
        .iter()
        .map(|&id| (id, false))
        .chain(windows.iter().map(|&id| (id, true)))
    {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        match desktop_capture::glance_at(id, window, stop) {
            Ok(Some(picture)) => {
                #[cfg(target_os = "linux")]
                let view = picture.view();
                #[cfg(not(target_os = "linux"))]
                let view = i420(&picture);
                let (source_width, source_height) = (view.width, view.height);
                let (width, height) = fit(source_width, source_height, (max_width, max_height));
                let mut rgba = vec![0; (width * height * 4) as usize];
                view.to_rgba(&mut scratch, &mut rgba, width, height);
                report(Report::Screen {
                    id,
                    source_width,
                    source_height,
                    window,
                    width,
                    height,
                    rgba,
                });
            }
            Ok(None) => tracing::info!(id, "no picture of the screen came"),
            Err(error) => tracing::warn!(id, "no picture of the screen: {error:#}"),
        }
    }
}
