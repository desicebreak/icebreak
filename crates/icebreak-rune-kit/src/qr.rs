//! The code Discord's phone app scans to link an account: made into a
//! picture once per address ([`Code::follow`]) and drawn with nearest
//! filtering, so each module stays a sharp square.

use qrcode::{Color as Module, QrCode};
use rune::{El, ImageFilter, Pixels, el};

/// Modules of white around the code, as the standard asks.
const QUIET: usize = 2;

/// The code shown, and the address it carries.
#[derive(Default)]
pub struct Code {
    address: String,
    pixels: Option<Pixels>,
}

impl Code {
    /// Makes the picture again when the address changed; none takes it
    /// away.
    pub fn follow(&mut self, address: Option<&str>) {
        match address {
            Some(address) if address == self.address => {}
            Some(address) => {
                address.clone_into(&mut self.address);
                self.pixels = picture(address);
            }
            None => {
                self.address.clear();
                self.pixels = None;
            }
        }
    }

    pub fn shown(&self) -> bool {
        self.pixels.is_some()
    }

    pub fn view(&self, side: f32) -> El {
        let square = el()
            .size(side, side)
            .radius(12.0)
            .fill(rune::Color::srgb(0xffffff));
        match &self.pixels {
            Some(pixels) => square.padding(8.0).child(
                el().w_full()
                    .h_full()
                    .pixels(pixels)
                    .image_filter(ImageFilter::Nearest),
            ),
            None => square,
        }
    }
}

/// One pixel a module, black on white.
fn picture(address: &str) -> Option<Pixels> {
    let code = QrCode::new(address.as_bytes()).ok()?;
    let width = code.width();
    let side = width + 2 * QUIET;
    let mut rgba = vec![0xff; side * side * 4];
    for (index, module) in code.to_colors().into_iter().enumerate() {
        if module == Module::Dark {
            let (x, y) = (index % width + QUIET, index / width + QUIET);
            let at = (y * side + x) * 4;
            rgba[at..at + 3].fill(0);
        }
    }
    let side = u32::try_from(side).ok()?;
    Some(Pixels::from_rgba(side, side, rgba))
}
