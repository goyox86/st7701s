//! `DrawTarget` of the modes with a framebuffer — writes to it, to be flushed
//! explicitly.

use super::buffering::{Area, Buffered, DoubleBuffered, SwapInterface, framebuffer_size};
use super::{St7701sColor, clip};
use crate::{ControllerInterface, DisplaySize, ResetInterface, St7701s};
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::prelude::*;
use embedded_graphics_core::primitives::Rectangle;

// The three draws below write to one frame, and return what they changed.

fn draw_pixels<COLOR: St7701sColor>(
    frame: &mut [u8],
    display: DisplaySize,
    pixels: impl IntoIterator<Item = Pixel<COLOR>>,
) -> Option<Area> {
    let w = display.width as i32;
    let h = display.height as i32;
    let bpp = COLOR::BYTES_PER_PIXEL;
    let stride = w as usize * bpp;

    let (mut x_min, mut x_max) = (i32::MAX, 0);
    let (mut y_min, mut y_max) = (i32::MAX, 0);

    for Pixel(p, color) in pixels {
        if p.x >= 0 && p.x < w && p.y >= 0 && p.y < h {
            let offset = p.y as usize * stride + p.x as usize * bpp;
            color.encode(&mut frame[offset..offset + bpp]);
            x_min = x_min.min(p.x);
            x_max = x_max.max(p.x);
            y_min = y_min.min(p.y);
            y_max = y_max.max(p.y);
        }
    }

    (y_min <= y_max).then(|| Area {
        x: x_min as u16,
        y: y_min as u16,
        width: (x_max - x_min + 1) as u16,
        height: (y_max - y_min + 1) as u16,
    })
}

fn draw_contiguous<COLOR: St7701sColor>(
    frame: &mut [u8],
    display: DisplaySize,
    area: &Rectangle,
    colors: impl IntoIterator<Item = COLOR>,
) -> Option<Area> {
    let on = clip(area, display)?;

    let bpp = COLOR::BYTES_PER_PIXEL;
    let stride = display.width as usize * bpp;
    let left = (on.x as i32 - area.top_left.x) as usize;
    let top = (on.y as i32 - area.top_left.y) as usize;
    // Source pixels between the end of one visible row and the next.
    let gap = area.size.width as usize - on.width as usize;

    let mut colors = colors.into_iter();
    let mut skip = top * area.size.width as usize + left;
    for y in on.y as usize..(on.y + on.height) as usize {
        if skip > 0 && colors.nth(skip - 1).is_none() {
            break;
        }
        let start = y * stride + on.x as usize * bpp;
        let row = &mut frame[start..start + on.width as usize * bpp];
        for px in row.chunks_exact_mut(bpp) {
            let Some(color) = colors.next() else {
                return Some(on);
            };
            color.encode(px);
        }
        skip = gap;
    }
    Some(on)
}

fn draw_solid<COLOR: St7701sColor>(frame: &mut [u8], display: DisplaySize, on: Area, color: COLOR) {
    if on == Area::whole(display) {
        COLOR::fill_row(color, &mut frame[..framebuffer_size::<COLOR>(display)]);
        return;
    }
    let bpp = COLOR::BYTES_PER_PIXEL;
    let stride = display.width as usize * bpp;
    for y in on.y as usize..(on.y + on.height) as usize {
        let start = y * stride + on.x as usize * bpp;
        COLOR::fill_row(color, &mut frame[start..start + on.width as usize * bpp]);
    }
}

impl<IFACE, RST, S, COLOR> DrawTarget for St7701s<IFACE, RST, Buffered<S, COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    COLOR: St7701sColor,
{
    type Color = COLOR;
    type Error = core::convert::Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        let changed = draw_pixels(&mut self.buffer.data, self.config, pixels);
        self.buffer.mark(changed);
        Ok(())
    }

    fn fill_contiguous<I>(&mut self, area: &Rectangle, colors: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Self::Color>,
    {
        let changed = draw_contiguous(&mut self.buffer.data, self.config, area, colors);
        self.buffer.mark(changed);
        Ok(())
    }

    fn fill_solid(&mut self, area: &Rectangle, color: Self::Color) -> Result<(), Self::Error> {
        if let Some(on) = clip(area, self.config) {
            draw_solid(&mut self.buffer.data, self.config, on, color);
            self.buffer.mark(Some(on));
        }
        Ok(())
    }
}

impl<IFACE, RST, S, COLOR> OriginDimensions for St7701s<IFACE, RST, Buffered<S, COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    COLOR: St7701sColor,
{
    fn size(&self) -> Size {
        Size::new(self.config.width as u32, self.config.height as u32)
    }
}

impl<IFACE, RST, S, COLOR> DrawTarget for St7701s<IFACE, RST, DoubleBuffered<S, COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    S: SwapInterface,
    COLOR: St7701sColor,
{
    type Color = COLOR;
    type Error = core::convert::Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        let display = self.config;
        let changed = draw_pixels(self.buffer.back(display, None), display, pixels);
        self.buffer.mark(changed);
        Ok(())
    }

    fn fill_contiguous<I>(&mut self, area: &Rectangle, colors: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Self::Color>,
    {
        let display = self.config;
        // Not said to be overwritten: there may be too few colors.
        let back = self.buffer.back(display, None);
        let changed = draw_contiguous(back, display, area, colors);
        self.buffer.mark(changed);
        Ok(())
    }

    fn fill_solid(&mut self, area: &Rectangle, color: Self::Color) -> Result<(), Self::Error> {
        let display = self.config;
        if let Some(on) = clip(area, display) {
            draw_solid(self.buffer.back(display, Some(on)), display, on, color);
            self.buffer.mark(Some(on));
        }
        Ok(())
    }
}

impl<IFACE, RST, S, COLOR> OriginDimensions for St7701s<IFACE, RST, DoubleBuffered<S, COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    COLOR: St7701sColor,
{
    fn size(&self) -> Size {
        Size::new(self.config.width as u32, self.config.height as u32)
    }
}
