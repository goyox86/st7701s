//! Framebuffer management, dirty-rectangle tracking and scan-out.

use alloc::boxed::Box;
use core::marker::PhantomData;
use core::ops::Range;

use super::St7701sColor;
use crate::{ControllerInterface, DisplaySize, ResetInterface, St7701s};

/// Holds either a static or heap-allocated framebuffer.
pub enum Framebuffer {
    /// Borrowed for the rest of the program, such as from a `static`.
    Static(&'static mut [u8]),
    /// Allocated; see [`heap`](Self::heap).
    Heap(Box<[u8]>),
}

impl Framebuffer {
    /// Allocate a zeroed heap framebuffer of `N` bytes.
    pub fn heap<const N: usize>() -> Self {
        // Not `Box::new([0; N])`, which may build the array on the stack.
        Framebuffer::Heap(alloc::vec![0u8; N].into_boxed_slice())
    }
}

impl core::ops::Deref for Framebuffer {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            Framebuffer::Static(arr) => arr,
            Framebuffer::Heap(boxed) => boxed,
        }
    }
}

impl core::ops::DerefMut for Framebuffer {
    fn deref_mut(&mut self) -> &mut [u8] {
        match self {
            Framebuffer::Static(arr) => arr,
            Framebuffer::Heap(boxed) => boxed,
        }
    }
}

/// Bytes in a frame of `COLOR` pixels.
pub const fn framebuffer_size<COLOR: St7701sColor>(display: DisplaySize) -> usize {
    display.width as usize * display.height as usize * COLOR::BYTES_PER_PIXEL
}

/// A rectangle of the display, in pixels. Never empty when the driver makes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    /// Leftmost column.
    pub x: u16,
    /// Topmost row.
    pub y: u16,
    /// Number of columns.
    pub width: u16,
    /// Number of rows.
    pub height: u16,
}

impl Area {
    /// All of the display.
    pub(super) fn whole(display: DisplaySize) -> Self {
        Self {
            x: 0,
            y: 0,
            width: display.width,
            height: display.height,
        }
    }

    /// Whole rows of the display, `y_end` included, if there are any.
    fn rows(display: DisplaySize, y_start: u16, y_end: u16) -> Option<Self> {
        let y_end = y_end.min(display.height - 1);
        (y_start <= y_end).then(|| Self {
            y: y_start,
            height: y_end - y_start + 1,
            ..Self::whole(display)
        })
    }

    fn contains(self, other: Self) -> bool {
        self.union(other) == self
    }

    /// Where each of its rows is in a frame of `COLOR` pixels.
    fn ranges<COLOR: St7701sColor>(
        self,
        display: DisplaySize,
    ) -> impl Iterator<Item = (u16, Range<usize>)> {
        let bpp = COLOR::BYTES_PER_PIXEL;
        let stride = display.width as usize * bpp;
        (self.y..self.y + self.height).map(move |y| {
            let start = y as usize * stride + self.x as usize * bpp;
            (y, start..start + self.width as usize * bpp)
        })
    }

    /// The smallest rectangle around both.
    pub fn union(self, other: Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        Self {
            x,
            y,
            width: (self.x + self.width).max(other.x + other.width) - x,
            height: (self.y + self.height).max(other.y + other.height) - y,
        }
    }
}

/// The host side of the RGB interface: whatever keeps sending frames to the
/// panel, such as an LCD peripheral with a DMA channel.
///
/// The host sends them from memory of its own, and the driver writes pixels
/// into it: every draw in the [`Unbuffered`](super::Unbuffered) mode, and what
/// changed on a flush in the [`Buffered`] mode.
pub trait ScanoutInterface {
    /// What a failed start or write returns.
    type Error;

    /// Start sending frames. Called once, after the controller's init
    /// sequence.
    fn start(&mut self) -> Result<(), Self::Error>;

    /// Store `pixels`, encoded by [`St7701sColor`], in row `y` from column `x`
    /// rightwards.
    ///
    /// They are whole pixels, at least one, and do not run past the end of the
    /// row.
    fn write(&mut self, x: u16, y: u16, pixels: &[u8]) -> Result<(), Self::Error>;

    /// A flush is complete: every pixel of `area` has been written since the
    /// last one, and nothing outside it.
    ///
    /// Only the buffered mode calls this. A host with two frames can show the
    /// one it wrote to, and bring the other up to date.
    fn end_frame(&mut self, area: Area) -> Result<(), Self::Error> {
        let _ = area;
        Ok(())
    }
}

/// A host that sends one of two frames while the driver draws in the other,
/// for the [`DoubleBuffered`] mode.
///
/// Both frames are the display's rows from the top without gaps, in the
/// encoding of [`St7701sColor`], and exist before [`start`](Self::start).
pub trait SwapInterface {
    /// What a failed start or swap returns.
    type Error;

    /// Start sending the front frame. Called once, after the controller's init
    /// sequence.
    fn start(&mut self) -> Result<(), Self::Error>;

    /// The front frame, which is on show, and the back one.
    fn frames(&self) -> (&[u8], &[u8]);

    /// The front frame, which is on show, and the back one to draw in.
    fn frames_mut(&mut self) -> (&[u8], &mut [u8]);

    /// Make the back frame the front one, from the next refresh on.
    ///
    /// Return once nothing reads the old front frame any more, as it is drawn
    /// in next. After an error the frames must not have traded places.
    fn swap(&mut self) -> Result<(), Self::Error>;
}

/// The smallest rectangle around whichever there are.
fn union(a: Option<Area>, b: Option<Area>) -> Option<Area> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.union(b)),
        (a, b) => a.or(b),
    }
}

/// Buffered mode with dirty-rectangle tracking.
///
/// All `DrawTarget` operations write to the internal framebuffer and
/// automatically track the rectangle they modified.
/// [`flush()`](St7701s::flush) writes only that rectangle to the host.
pub struct Buffered<S, COLOR: St7701sColor = embedded_graphics_core::pixelcolor::Rgb565> {
    pub(crate) data: Framebuffer,
    pub(crate) dirty: Option<Area>,
    pub(crate) scanout: S,
    _color: PhantomData<COLOR>,
}

impl<S, COLOR: St7701sColor> Buffered<S, COLOR> {
    pub(super) fn new(data: Framebuffer, scanout: S) -> Self {
        Self {
            data,
            dirty: None,
            scanout,
            _color: PhantomData,
        }
    }

    #[inline]
    pub(super) fn mark(&mut self, area: Option<Area>) {
        self.dirty = union(self.dirty, area);
    }
}

impl<IFACE, RST, S, COLOR> St7701s<IFACE, RST, Buffered<S, COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    S: ScanoutInterface,
    COLOR: St7701sColor,
{
    /// Write the dirty region of the framebuffer to the host.
    ///
    /// If nothing has been drawn since the last flush, this is a no-op. If it
    /// fails, the region stays dirty.
    pub fn flush(&mut self) -> Result<(), S::Error> {
        let Some(area) = self.buffer.dirty else {
            return Ok(());
        };
        let Buffered { data, scanout, .. } = &mut self.buffer;
        for (y, row) in area.ranges::<COLOR>(self.config) {
            scanout.write(area.x, y, &data[row])?;
        }
        scanout.end_frame(area)?;
        self.buffer.dirty = None;
        Ok(())
    }

    /// Write the entire framebuffer, ignoring the dirty region.
    pub fn full_flush(&mut self) -> Result<(), S::Error> {
        self.mark_all_dirty();
        self.flush()
    }

    /// Get the framebuffer as a mutable byte slice. Follow direct writes with
    /// [`mark_dirty`](Self::mark_dirty).
    pub fn framebuffer_mut(&mut self) -> &mut [u8] {
        &mut self.buffer.data
    }

    /// Get the framebuffer as an immutable byte slice.
    pub fn framebuffer(&self) -> &[u8] {
        &self.buffer.data
    }

    /// Mutable access to the scan-out interface.
    pub fn scanout_mut(&mut self) -> &mut S {
        &mut self.buffer.scanout
    }

    /// Mark a vertical band of whole rows as dirty, `y_end` included.
    ///
    /// Rows past the display are ignored, as is a band that ends before it
    /// starts.
    pub fn mark_dirty(&mut self, y_start: u16, y_end: u16) {
        self.buffer.mark(Area::rows(self.config, y_start, y_end));
    }

    /// Mark the entire framebuffer as dirty.
    pub fn mark_all_dirty(&mut self) {
        self.mark_dirty(0, self.config.height - 1);
    }

    /// Returns `true` if no draw operations have occurred since the last flush.
    pub fn is_clean(&self) -> bool {
        self.buffer.dirty.is_none()
    }
}

/// Double-buffered mode, which draws in the frame the host is not sending.
///
/// The host has both frames, so the driver needs no memory for one. All
/// `DrawTarget` operations write to the back frame, and
/// [`flush()`](St7701s::flush) shows it. What the last flush changed is copied
/// to the new back frame when something is next drawn, unless that covers it.
pub struct DoubleBuffered<S, COLOR: St7701sColor = embedded_graphics_core::pixelcolor::Rgb565> {
    pub(super) scanout: S,
    dirty: Option<Area>,
    /// Where the back frame still lacks what the front one shows. Set only
    /// while nothing has been drawn since the last flush.
    stale: Option<Area>,
    _color: PhantomData<COLOR>,
}

impl<S: SwapInterface, COLOR: St7701sColor> DoubleBuffered<S, COLOR> {
    pub(super) fn new(scanout: S, display: DisplaySize) -> Self {
        Self {
            scanout,
            dirty: None,
            // Nothing says that they start out the same.
            stale: Some(Area::whole(display)),
            _color: PhantomData,
        }
    }

    #[inline]
    pub(super) fn mark(&mut self, area: Option<Area>) {
        self.dirty = union(self.dirty, area);
    }

    /// The back frame to draw in, up to date except in `overwritten`, which
    /// the caller must then fill.
    pub(super) fn back(&mut self, display: DisplaySize, overwritten: Option<Area>) -> &mut [u8] {
        let (front, back) = self.scanout.frames_mut();
        if let Some(stale) = self.stale.take()
            && !overwritten.is_some_and(|o| o.contains(stale))
        {
            for (_, row) in stale.ranges::<COLOR>(display) {
                back[row.clone()].copy_from_slice(&front[row]);
            }
        }
        back
    }

    /// The frame with everything drawn so far.
    pub(super) fn current(&self) -> &[u8] {
        let (front, back) = self.scanout.frames();
        if self.stale.is_some() { front } else { back }
    }
}

impl<IFACE, RST, S, COLOR> St7701s<IFACE, RST, DoubleBuffered<S, COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    S: SwapInterface,
    COLOR: St7701sColor,
{
    /// Show what has been drawn, by swapping the frames.
    ///
    /// Waits until the host is done with the frame it was sending. If nothing
    /// has been drawn since the last flush, this is a no-op. If it fails, the
    /// drawing stays to be flushed.
    pub fn flush(&mut self) -> Result<(), S::Error> {
        let Some(area) = self.buffer.dirty else {
            return Ok(());
        };
        // Rows can be marked without drawing.
        self.buffer.back(self.config, None);
        self.buffer.scanout.swap()?;
        self.buffer.dirty = None;
        self.buffer.stale = Some(area);
        Ok(())
    }

    /// Show the back frame, even if nothing has been drawn.
    pub fn full_flush(&mut self) -> Result<(), S::Error> {
        self.mark_all_dirty();
        self.flush()
    }

    /// Get the frame to draw in as a mutable byte slice. Follow direct writes
    /// with [`mark_dirty`](Self::mark_dirty).
    pub fn framebuffer_mut(&mut self) -> &mut [u8] {
        self.buffer.back(self.config, None)
    }

    /// Get the frame with everything drawn so far as an immutable byte slice.
    pub fn framebuffer(&self) -> &[u8] {
        self.buffer.current()
    }

    /// Mutable access to the scan-out interface.
    pub fn scanout_mut(&mut self) -> &mut S {
        &mut self.buffer.scanout
    }

    /// Mark a vertical band of whole rows as dirty, `y_end` included.
    ///
    /// Rows past the display are ignored, as is a band that ends before it
    /// starts.
    pub fn mark_dirty(&mut self, y_start: u16, y_end: u16) {
        self.buffer.mark(Area::rows(self.config, y_start, y_end));
    }

    /// Mark the entire frame as dirty.
    pub fn mark_all_dirty(&mut self) {
        self.mark_dirty(0, self.config.height - 1);
    }

    /// Returns `true` if no draw operations have occurred since the last flush.
    pub fn is_clean(&self) -> bool {
        self.buffer.dirty.is_none()
    }
}
