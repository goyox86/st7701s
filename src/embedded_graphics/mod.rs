//! `embedded-graphics` integration for the ST7701S driver.
//!
//! Compiled only when the `embedded-graphics` cargo feature is enabled (on by
//! default).

mod buffering;
mod draw_target;
mod readback;
mod unbuffered;

pub use buffering::{
    Area, Buffered, DoubleBuffered, Framebuffer, ScanoutInterface, SwapInterface, framebuffer_size,
};
pub use unbuffered::Unbuffered;

use embedded_graphics_core::pixelcolor::raw::{RawData, RawU16};
use embedded_graphics_core::pixelcolor::{Rgb565, Rgb888, RgbColor};
use embedded_graphics_core::prelude::{PixelColor, Point, Size};
use embedded_graphics_core::primitives::Rectangle;
use embedded_hal::delay::DelayNs;

use crate::{
    ColorMode, ControllerInterface, DisplaySize, DriverError, DriverResult, ResetInterface,
    St7701s, St7701sBuilder,
};

/// Pixel color encoding, as the host keeps pixels in memory.
///
/// Pixels are little-endian, with the lowest bit of blue first, as RGB
/// peripherals read them from memory. This is the opposite of what controllers
/// with a serial pixel interface expect.
pub trait St7701sColor: PixelColor + Copy {
    /// Bytes each pixel takes, from 1 to 4.
    const BYTES_PER_PIXEL: usize;

    /// Encode a single pixel into `out[..BYTES_PER_PIXEL]`.
    fn encode(self, out: &mut [u8]);

    /// Decode a single pixel from `bytes[..BYTES_PER_PIXEL]` — the inverse of
    /// [`encode`](Self::encode). Used by framebuffer read-back.
    fn decode(bytes: &[u8]) -> Self;

    /// Fill a row slice with a single repeated color.
    fn fill_row(color: Self, row: &mut [u8]) {
        let bpp = Self::BYTES_PER_PIXEL;
        let mut px = [0u8; 4];
        color.encode(&mut px[..bpp]);
        for chunk in row.chunks_exact_mut(bpp) {
            chunk.copy_from_slice(&px[..bpp]);
        }
    }
}

impl St7701sColor for Rgb565 {
    const BYTES_PER_PIXEL: usize = 2;

    #[inline]
    fn encode(self, out: &mut [u8]) {
        out[..2].copy_from_slice(&RawU16::from(self).into_inner().to_le_bytes());
    }

    #[inline]
    fn decode(bytes: &[u8]) -> Self {
        Rgb565::from(RawU16::new(u16::from_le_bytes([bytes[0], bytes[1]])))
    }

    /// Stores two pixels per aligned 32-bit word rather than a byte at a
    /// time; a color of two equal bytes is a byte fill.
    fn fill_row(color: Self, row: &mut [u8]) {
        let mut px = [0u8; 2];
        color.encode(&mut px);
        // Whole pixels only, as the per-pixel fill writes.
        let len = row.len() & !1;
        let row = &mut row[..len];
        if px[0] == px[1] {
            row.fill(px[0]);
            return;
        }
        // SAFETY: any four bytes are a valid `u32`.
        let (head, words, tail) = unsafe { row.align_to_mut::<u32>() };
        // Byte `i` of the row is `px[i % 2]`.
        for (i, b) in head.iter_mut().enumerate() {
            *b = px[i & 1];
        }
        let (a, b) = (px[head.len() & 1], px[(head.len() + 1) & 1]);
        words.fill(u32::from_ne_bytes([a, b, a, b]));
        // Words are an even number of bytes, so the tail starts like them.
        for (i, t) in tail.iter_mut().enumerate() {
            *t = if i & 1 == 0 { a } else { b };
        }
    }
}

impl St7701sColor for Rgb888 {
    const BYTES_PER_PIXEL: usize = 3;

    #[inline]
    fn encode(self, out: &mut [u8]) {
        out[..3].copy_from_slice(&[self.b(), self.g(), self.r()]);
    }

    #[inline]
    fn decode(bytes: &[u8]) -> Self {
        Rgb888::new(bytes[2], bytes[1], bytes[0])
    }
}

/// The part of `area` on the display, if any.
fn clip(area: &Rectangle, display: DisplaySize) -> Option<Area> {
    let bounds = Rectangle::new(
        Point::zero(),
        Size::new(display.width as u32, display.height as u32),
    );
    let on = area.intersection(&bounds);
    (!on.is_zero_sized()).then_some(Area {
        x: on.top_left.x as u16,
        y: on.top_left.y as u16,
        width: on.size.width as u16,
        height: on.size.height as u16,
    })
}

impl<IFACE, RST> St7701sBuilder<IFACE, RST, ()>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    /// Opt into `DrawTarget` support without a framebuffer in the driver: each
    /// draw goes straight to `scanout`.
    ///
    /// ```ignore
    /// .unbuffered::<Rgb565, _>(rgb_panel)
    /// ```
    pub fn unbuffered<COLOR: St7701sColor, S: ScanoutInterface>(
        self,
        scanout: S,
    ) -> St7701sBuilder<IFACE, RST, Unbuffered<S, COLOR>> {
        St7701sBuilder {
            interface: self.interface,
            reset: self.reset,
            config: self.config,
            init_commands: self.init_commands,
            buffer: Unbuffered::new(scanout),
        }
    }

    /// Opt into a framebuffer with `DrawTarget` support, flushed to `scanout`.
    ///
    /// ```ignore
    /// .buffered::<Rgb565, _>(Framebuffer::heap::<FB_SIZE>(), rgb_panel)
    /// ```
    pub fn buffered<COLOR: St7701sColor, S: ScanoutInterface>(
        self,
        framebuffer: Framebuffer,
        scanout: S,
    ) -> St7701sBuilder<IFACE, RST, Buffered<S, COLOR>> {
        St7701sBuilder {
            interface: self.interface,
            reset: self.reset,
            config: self.config,
            init_commands: self.init_commands,
            buffer: Buffered::new(framebuffer, scanout),
        }
    }

    /// Opt into `DrawTarget` support that draws in the one of the host's two
    /// frames that is not on show.
    ///
    /// ```ignore
    /// .double_buffered::<Rgb565, _>(rgb_panel)
    /// ```
    pub fn double_buffered<COLOR: St7701sColor, S: SwapInterface>(
        self,
        scanout: S,
    ) -> St7701sBuilder<IFACE, RST, DoubleBuffered<S, COLOR>> {
        St7701sBuilder {
            interface: self.interface,
            reset: self.reset,
            config: self.config,
            init_commands: self.init_commands,
            buffer: DoubleBuffered::new(scanout, self.config),
        }
    }
}

impl<IFACE, RST, S, COLOR> St7701sBuilder<IFACE, RST, Unbuffered<S, COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    S: ScanoutInterface,
    COLOR: St7701sColor,
{
    /// Run the controller's init sequence, then start sending frames.
    ///
    /// Fails with [`DriverError::InvalidConfiguration`], before touching the
    /// panel, if the display is empty.
    #[allow(clippy::type_complexity)]
    pub fn build<DELAY>(
        self,
        color: ColorMode,
        delay: &mut DELAY,
    ) -> DriverResult<St7701s<IFACE, RST, Unbuffered<S, COLOR>>, IFACE, RST, S::Error>
    where
        DELAY: DelayNs,
    {
        if framebuffer_size::<COLOR>(self.config) == 0 {
            return Err(DriverError::InvalidConfiguration("Display has no pixels"));
        }
        let mut driver = self.init(color, delay)?;
        driver
            .buffer
            .scanout
            .start()
            .map_err(DriverError::ScanoutError)?;
        Ok(driver)
    }
}

impl<IFACE, RST, S, COLOR> St7701sBuilder<IFACE, RST, Buffered<S, COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    S: ScanoutInterface,
    COLOR: St7701sColor,
{
    /// Run the controller's init sequence, then start the scan-out.
    ///
    /// Fails with [`DriverError::InvalidConfiguration`], before touching the
    /// panel, if the display is empty or the framebuffer smaller than it.
    #[allow(clippy::type_complexity)]
    pub fn build<DELAY>(
        self,
        color: ColorMode,
        delay: &mut DELAY,
    ) -> DriverResult<St7701s<IFACE, RST, Buffered<S, COLOR>>, IFACE, RST, S::Error>
    where
        DELAY: DelayNs,
    {
        let frame = framebuffer_size::<COLOR>(self.config);
        if frame == 0 {
            return Err(DriverError::InvalidConfiguration("Display has no pixels"));
        }
        if self.buffer.data.len() < frame {
            return Err(DriverError::InvalidConfiguration(
                "Framebuffer smaller than the display",
            ));
        }
        let mut driver = self.init(color, delay)?;
        driver
            .buffer
            .scanout
            .start()
            .map_err(DriverError::ScanoutError)?;
        Ok(driver)
    }
}

impl<IFACE, RST, S, COLOR> St7701sBuilder<IFACE, RST, DoubleBuffered<S, COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    S: SwapInterface,
    COLOR: St7701sColor,
{
    /// Run the controller's init sequence, then start sending frames.
    ///
    /// Fails with [`DriverError::InvalidConfiguration`], before touching the
    /// panel, if the display is empty or either frame smaller than it.
    #[allow(clippy::type_complexity)]
    pub fn build<DELAY>(
        self,
        color: ColorMode,
        delay: &mut DELAY,
    ) -> DriverResult<St7701s<IFACE, RST, DoubleBuffered<S, COLOR>>, IFACE, RST, S::Error>
    where
        DELAY: DelayNs,
    {
        let frame = framebuffer_size::<COLOR>(self.config);
        if frame == 0 {
            return Err(DriverError::InvalidConfiguration("Display has no pixels"));
        }
        let (front, back) = self.buffer.scanout.frames();
        if front.len() < frame || back.len() < frame {
            return Err(DriverError::InvalidConfiguration(
                "Frames smaller than the display",
            ));
        }
        let mut driver = self.init(color, delay)?;
        driver
            .buffer
            .scanout
            .start()
            .map_err(DriverError::ScanoutError)?;
        Ok(driver)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb565_fill_row_writes_what_the_per_pixel_fill_writes() {
        // Red, teal, and 0x2121, whose two bytes match.
        let colors = [
            Rgb565::new(31, 0, 0),
            Rgb565::new(0, 63, 31),
            Rgb565::new(4, 9, 1),
            Rgb565::BLACK,
        ];
        for color in colors {
            let mut px = [0u8; 2];
            color.encode(&mut px);
            // Every start mod 4 and every length, odd ones included.
            for start in 0..8 {
                for len in 0..=24 {
                    let mut want = [0xA5u8; 40];
                    let mut got = want;
                    for chunk in want[start..start + len].as_chunks_mut::<2>().0 {
                        *chunk = px;
                    }
                    Rgb565::fill_row(color, &mut got[start..start + len]);
                    assert_eq!(got, want, "{color:?} from byte {start}, {len} bytes");
                }
            }
        }
    }
}
