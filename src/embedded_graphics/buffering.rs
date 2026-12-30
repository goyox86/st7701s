//! Framebuffer management, dirty-rectangle tracking and scan-out.

use alloc::boxed::Box;
use core::marker::PhantomData;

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
/// The host scans out memory of its own, so the driver's framebuffer can be
/// drawn to at any time without half-drawn frames on the panel.
pub trait ScanoutInterface {
    /// What a failed start or present returns.
    type Error;

    /// Start sending frames. Called once, after the controller's init
    /// sequence.
    fn start(&mut self) -> Result<(), Self::Error>;

    /// Show `area` of `frame`.
    ///
    /// `frame` is one whole frame, `stride` bytes per row, and is only
    /// borrowed for the call: copy `area` out of it. Pixels outside `area`
    /// have not changed since they were last presented.
    fn present(&mut self, frame: &[u8], stride: usize, area: Area) -> Result<(), Self::Error>;
}

/// Buffered mode with dirty-rectangle tracking.
///
/// All `DrawTarget` operations write to the internal framebuffer and
/// automatically track the rectangle they modified.
/// [`flush()`](St7701s::flush) presents only that rectangle.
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
    pub(super) fn mark(&mut self, area: Area) {
        self.dirty = Some(self.dirty.map_or(area, |d| d.union(area)));
    }
}

impl<IFACE, RST, S, COLOR> St7701s<IFACE, RST, Buffered<S, COLOR>>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
    S: ScanoutInterface,
    COLOR: St7701sColor,
{
    /// Present the dirty region of the framebuffer.
    ///
    /// If nothing has been drawn since the last flush, this is a no-op. If it
    /// fails, the region stays dirty.
    pub fn flush(&mut self) -> Result<(), S::Error> {
        let Some(area) = self.buffer.dirty else {
            return Ok(());
        };
        let frame = framebuffer_size::<COLOR>(self.config);
        let stride = self.config.width as usize * COLOR::BYTES_PER_PIXEL;
        self.buffer
            .scanout
            .present(&self.buffer.data[..frame], stride, area)?;
        self.buffer.dirty = None;
        Ok(())
    }

    /// Present the entire framebuffer, ignoring the dirty region.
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
        let y_end = y_end.min(self.config.height - 1);
        if y_start > y_end {
            return;
        }
        self.buffer.mark(Area {
            x: 0,
            y: y_start,
            width: self.config.width,
            height: y_end - y_start + 1,
        });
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
