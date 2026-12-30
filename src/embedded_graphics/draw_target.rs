//! `DrawTarget` implementation — writes to the framebuffer, flushed explicitly.

use super::St7701sColor;
use super::buffering::{Area, Buffered, framebuffer_size};
use crate::{ControllerInterface, DisplaySize, ResetInterface, St7701s};
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::prelude::*;
use embedded_graphics_core::primitives::Rectangle;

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
        let w = self.config.width as i32;
        let h = self.config.height as i32;
        let bpp = COLOR::BYTES_PER_PIXEL;
        let stride = w as usize * bpp;

        let (mut x_min, mut x_max) = (i32::MAX, 0);
        let (mut y_min, mut y_max) = (i32::MAX, 0);

        for Pixel(p, color) in pixels {
            if p.x >= 0 && p.x < w && p.y >= 0 && p.y < h {
                let offset = p.y as usize * stride + p.x as usize * bpp;
                color.encode(&mut self.buffer.data[offset..offset + bpp]);
                x_min = x_min.min(p.x);
                x_max = x_max.max(p.x);
                y_min = y_min.min(p.y);
                y_max = y_max.max(p.y);
            }
        }

        if y_min <= y_max {
            self.buffer.mark(Area {
                x: x_min as u16,
                y: y_min as u16,
                width: (x_max - x_min + 1) as u16,
                height: (y_max - y_min + 1) as u16,
            });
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
        self.buffer.mark(on);

        let bpp = COLOR::BYTES_PER_PIXEL;
        let stride = self.config.width as usize * bpp;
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
            let row = &mut self.buffer.data[start..start + on.width as usize * bpp];
            for px in row.chunks_exact_mut(bpp) {
                let Some(color) = colors.next() else {
                    return Ok(());
                };
                color.encode(px);
            }
            skip = gap;
        }
        Ok(())
    }

    fn fill_solid(&mut self, area: &Rectangle, color: Self::Color) -> Result<(), Self::Error> {
        let Some(on) = clip(area, self.config) else {
            return Ok(());
        };
        self.buffer.mark(on);

        let bpp = COLOR::BYTES_PER_PIXEL;
        let stride = self.config.width as usize * bpp;
        for y in on.y as usize..(on.y + on.height) as usize {
            let start = y * stride + on.x as usize * bpp;
            COLOR::fill_row(
                color,
                &mut self.buffer.data[start..start + on.width as usize * bpp],
            );
        }
        Ok(())
    }

    fn clear(&mut self, color: Self::Color) -> Result<(), Self::Error> {
        let frame = framebuffer_size::<COLOR>(self.config);
        COLOR::fill_row(color, &mut self.buffer.data[..frame]);
        self.buffer.mark(Area {
            x: 0,
            y: 0,
            width: self.config.width,
            height: self.config.height,
        });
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
