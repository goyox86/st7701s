//! `DrawTarget` without a framebuffer — each draw goes straight to the host.

use core::marker::PhantomData;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::prelude::*;
use embedded_graphics_core::primitives::Rectangle;

use super::{ScanoutInterface, St7701sColor, clip};
use crate::{ControllerInterface, ResetInterface, St7701s};

/// Bytes encoded on the stack before they are written. Whole pixels at 2, 3
/// and 4 bytes each.
const CHUNK: usize = 384;

/// Unbuffered mode: every draw goes to the [`ScanoutInterface`] as it happens.
pub struct Unbuffered<S, COLOR: St7701sColor = embedded_graphics_core::pixelcolor::Rgb565> {
    pub(super) scanout: S,
    _color: PhantomData<COLOR>,
}

impl<S, COLOR: St7701sColor> Unbuffered<S, COLOR> {
    pub(super) fn new(scanout: S) -> Self {
        Self {
            scanout,
            _color: PhantomData,
        }
    }
}

impl<IFACE, RST, S, COLOR> St7701s<IFACE, RST, Unbuffered<S, COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    S: ScanoutInterface,
    COLOR: St7701sColor,
{
    /// Mutable access to the scan-out interface.
    pub fn scanout_mut(&mut self) -> &mut S {
        &mut self.buffer.scanout
    }
}

impl<IFACE, RST, S, COLOR> DrawTarget for St7701s<IFACE, RST, Unbuffered<S, COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    S: ScanoutInterface,
    COLOR: St7701sColor,
{
    type Color = COLOR;
    type Error = S::Error;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        let bounds = self.bounding_box();
        let mut px = [0u8; CHUNK];
        let px = &mut px[..COLOR::BYTES_PER_PIXEL];
        for Pixel(p, color) in pixels {
            if bounds.contains(p) {
                color.encode(px);
                self.buffer.scanout.write(p.x as u16, p.y as u16, px)?;
            }
        }
        Ok(())
    }

    fn fill_contiguous<I>(&mut self, area: &Rectangle, colors: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Self::Color>,
    {
        let Some(on) = clip(area, self.config) else {
            return Ok(());
        };
        let bpp = COLOR::BYTES_PER_PIXEL;
        let mut chunk = [0u8; CHUNK];
        let per_chunk = CHUNK / bpp;

        let left = (on.x as i32 - area.top_left.x) as usize;
        let top = (on.y as i32 - area.top_left.y) as usize;
        // Source pixels between the end of one visible row and the next.
        let gap = area.size.width as usize - on.width as usize;

        let mut colors = colors.into_iter();
        let mut skip = top * area.size.width as usize + left;
        for y in on.y..on.y + on.height {
            if skip > 0 && colors.nth(skip - 1).is_none() {
                break;
            }
            let mut done = 0;
            while done < on.width as usize {
                let want = per_chunk.min(on.width as usize - done);
                let mut got = 0;
                // Slots first, so that `zip` takes no color past the last one.
                for (px, color) in chunk[..want * bpp].chunks_exact_mut(bpp).zip(&mut colors) {
                    color.encode(px);
                    got += 1;
                }
                if got > 0 {
                    let x = on.x + done as u16;
                    self.buffer.scanout.write(x, y, &chunk[..got * bpp])?;
                }
                if got < want {
                    return Ok(());
                }
                done += got;
            }
            skip = gap;
        }
        Ok(())
    }

    fn fill_solid(&mut self, area: &Rectangle, color: Self::Color) -> Result<(), Self::Error> {
        let Some(on) = clip(area, self.config) else {
            return Ok(());
        };
        let bpp = COLOR::BYTES_PER_PIXEL;
        let mut chunk = [0u8; CHUNK];
        let per_chunk = CHUNK / bpp;
        let width = on.width as usize;
        COLOR::fill_row(color, &mut chunk[..width.min(per_chunk) * bpp]);

        for y in on.y..on.y + on.height {
            for done in (0..width).step_by(per_chunk) {
                let count = per_chunk.min(width - done);
                let x = on.x + done as u16;
                self.buffer.scanout.write(x, y, &chunk[..count * bpp])?;
            }
        }
        Ok(())
    }
}

impl<IFACE, RST, S, COLOR> OriginDimensions for St7701s<IFACE, RST, Unbuffered<S, COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    COLOR: St7701sColor,
{
    fn size(&self) -> Size {
        Size::new(self.config.width as u32, self.config.height as u32)
    }
}
