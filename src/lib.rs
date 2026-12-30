//! # ST7701S Driver Crate
//!
//! An `embedded-graphics` compatible driver for the Sitronix ST7701S TFT-LCD
//! display controller (up to 480x864, 16.7M color).
//!
//! The ST7701S has **no display RAM**. Commands go over a slow 3-wire serial
//! link, and the pixels over a parallel RGB interface that the host must keep
//! refreshing for as long as the picture should stay on. The driver is generic
//! over the three:
//!
//! - [`ControllerInterface`] sends commands. [`ThreeWireSpi`] implements it on
//!   any three output pins.
//! - [`ResetInterface`] drives the reset pin. [`NoReset`] is for boards that do
//!   not connect one.
//! - `ScanoutInterface` hands pixels to the host's RGB peripheral, or
//!   `SwapInterface` does if it has two frames to draw in directly.
//!
//! ## Modes
//!
//! | Mode | Type | RAM | `DrawTarget` | Pixels |
//! |------|------|-----|--------------|--------|
//! | Control only (default) | `St7701s<I, R>` | 0 | No | Yours to send |
//! | **Unbuffered** | `St7701s<I, R, Unbuffered<S, C>>` | 0 | Yes | Written as they are drawn |
//! | **Buffered** | `St7701s<I, R, Buffered<S, C>>` | 1x FB | Yes (infallible) | `flush()` (dirty-aware) |
//! | **Double-buffered** | `St7701s<I, R, DoubleBuffered<S, C>>` | 0 | Yes (infallible) | `flush()` (swaps) |
//!
//! "RAM" is what the driver itself holds. To refresh the panel, the host needs
//! memory for a frame in every mode, and for two in the double-buffered one.
//!
//! In the unbuffered mode every draw goes straight to that memory, so a
//! drawing in progress can be seen on the panel.
//!
//! ```ignore
//! let mut display = St7701s::builder(spi, NoReset, size)
//!     .with_init_commands(PANEL_INIT)
//!     .unbuffered::<Rgb565, _>(rgb_panel)
//!     .build(ColorMode::Rgb565, &mut delay)
//!     .unwrap();
//!
//! Circle::new(Point::new(100, 100), 50)
//!     .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
//!     .draw(&mut display)
//!     .unwrap(); // on the panel
//! ```
//!
//! In the buffered mode all `DrawTarget` operations write to an internal
//! framebuffer and track the rectangle they changed.
//! `flush()` writes only that rectangle through the `ScanoutInterface`.
//!
//! ```ignore
//! let mut display = St7701s::builder(spi, NoReset, size)
//!     .with_init_commands(PANEL_INIT)
//!     .buffered::<Rgb565, _>(Framebuffer::heap::<FB>(), rgb_panel)
//!     .build(ColorMode::Rgb565, &mut delay)
//!     .unwrap();
//!
//! Circle::new(Point::new(100, 100), 50)
//!     .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
//!     .draw(&mut display)
//!     .unwrap(); // cannot fail
//! display.flush().unwrap(); // writes only the affected rectangle
//! ```
//!
//! In the double-buffered mode they write to the one of the host's two frames
//! that is not on show, and `flush()` swaps the two. A drawing in progress is
//! never seen, and there is no third frame to copy from.
//!
//! ```ignore
//!     .double_buffered::<Rgb565, _>(rgb_panel)
//! ```
//!
//! ## Panel settings
//!
//! Gamma, voltages and gate timing belong to the glass, not to the controller.
//! Unless the module's are stored in the controller's NVM, pass the vendor's
//! table to `with_init_commands`.
//!
//! See [`commands`] for the register set from the datasheet.

#![no_std]
#![warn(missing_docs)]

extern crate alloc;

pub mod commands;
mod three_wire;

pub use three_wire::ThreeWireSpi;

// -- embedded-graphics integration (single feature gate) --------------------
#[cfg(feature = "embedded-graphics")]
mod embedded_graphics;
#[cfg(feature = "embedded-graphics")]
pub use embedded_graphics::*;

use core::convert::Infallible;

use embedded_hal::delay::DelayNs;

// ---------------------------------------------------------------------------
// Display geometry
// ---------------------------------------------------------------------------

/// Display dimensions in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplaySize {
    /// Pixels per row.
    pub width: u16,
    /// Number of rows.
    pub height: u16,
}

impl DisplaySize {
    /// A display of `width` by `height` pixels.
    pub const fn new(width: u16, height: u16) -> Self {
        Self { width, height }
    }
}

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Driver errors, generic over the interface, reset and scan-out error types.
#[derive(Debug)]
pub enum DriverError<InterfaceError, ResetError, ScanoutError = Infallible> {
    /// The [`ControllerInterface`] failed.
    InterfaceError(InterfaceError),
    /// The [`ResetInterface`] failed.
    ResetError(ResetError),
    /// The `ScanoutInterface` or `SwapInterface` failed.
    ScanoutError(ScanoutError),
    /// The settings do not fit together; the text says why.
    InvalidConfiguration(&'static str),
}

/// Convenience alias for results from driver operations.
pub type DriverResult<T, IFACE, RST, S = Infallible> = Result<
    T,
    DriverError<<IFACE as ControllerInterface>::Error, <RST as ResetInterface>::Error, S>,
>;

// ---------------------------------------------------------------------------
// Interface traits
// ---------------------------------------------------------------------------

/// Command interface of the ST7701S. With the RGB interface this is always
/// the serial one; see [`ThreeWireSpi`].
pub trait ControllerInterface {
    /// What a failed transfer returns.
    type Error;

    /// Send a command byte with no parameters.
    fn send_command(&mut self, cmd: u8) -> Result<(), Self::Error>;

    /// Send a command byte followed by its parameters.
    fn send_command_with_data(&mut self, cmd: u8, data: &[u8]) -> Result<(), Self::Error>;
}

/// Hardware reset control for the ST7701S.
pub trait ResetInterface {
    /// What a failed reset returns.
    type Error;

    /// Perform the hardware reset sequence.
    ///
    /// Per the ST7701S datasheet (section 7.5.5, p.54): pull RESX low for
    /// at least 10 µs, then high, then wait 120 ms before Sleep Out.
    fn reset(&mut self) -> Result<(), Self::Error>;
}

/// For boards that do not connect the controller's reset pin.
///
/// Custom init commands must then start with
/// [`SWRESET`](commands::SWRESET) and 120 ms, as the default ones do: the
/// controller keeps its registers when only the host restarts.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoReset;

impl ResetInterface for NoReset {
    type Error = Infallible;

    fn reset(&mut self) -> Result<(), Infallible> {
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Color mode
// ---------------------------------------------------------------------------

/// How the RGB data lines are wired, for the controller's COLMOD register.
///
/// This is about the pads the board connects (datasheet table 12, p.73), not
/// about the framebuffer: a host with 16 data lines often drives a panel wired
/// for 18 bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    /// 16 data lines (COLMOD 0x50)
    Rgb565,
    /// 18 data lines (COLMOD 0x60)
    Rgb666,
    /// 24 data lines (COLMOD 0x70)
    Rgb888,
}

impl ColorMode {
    /// The parameter for [`COLMOD`](commands::COLMOD).
    pub const fn colmod_param(&self) -> u8 {
        match self {
            ColorMode::Rgb565 => 0x50,
            ColorMode::Rgb666 => 0x60,
            ColorMode::Rgb888 => 0x70,
        }
    }
}

// ---------------------------------------------------------------------------
// Driver
// ---------------------------------------------------------------------------

/// One step of an init sequence: `(command, parameters, delay_ms)`.
pub type InitCommand = (u8, &'static [u8], u16);

/// Driver for the ST7701S TFT-LCD display controller.
///
/// Generic over:
/// - `IFACE`: command interface ([`ControllerInterface`])
/// - `RST`: reset pin ([`ResetInterface`])
/// - `BUF`: buffer state — `()` for control only (default), or `Unbuffered`,
///   `Buffered` or `DoubleBuffered` when the `embedded-graphics` feature is
///   enabled.
pub struct St7701s<IFACE, RST, BUF = ()>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    interface: IFACE,
    reset: RST,
    pub(crate) config: DisplaySize,
    #[allow(dead_code)] // typestate parameter; read only by the drawing modes
    pub(crate) buffer: BUF,
}

/// Builder for [`St7701s`].
///
/// Defaults to a control-only instance. With the `embedded-graphics` feature,
/// call `.unbuffered()`, `.buffered()` or `.double_buffered()` before `.build()`
/// for one that is a `DrawTarget`.
pub struct St7701sBuilder<IFACE, RST, BUF = ()>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    pub(crate) interface: IFACE,
    pub(crate) reset: RST,
    pub(crate) config: DisplaySize,
    pub(crate) init_commands: Option<&'static [InitCommand]>,
    pub(crate) buffer: BUF,
}

impl<IFACE, RST, BUF> St7701sBuilder<IFACE, RST, BUF>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    /// Provide a custom init command sequence.
    ///
    /// Each entry is `(command, &data, delay_ms)`. The caller is responsible
    /// for the complete sequence including sleep-out, COLMOD, and display-on;
    /// the color mode passed to `build()` is not sent.
    pub fn with_init_commands(mut self, commands: &'static [InitCommand]) -> Self {
        self.init_commands = Some(commands);
        self
    }

    /// Reset the controller and run its init sequence.
    pub(crate) fn init<DELAY, S>(
        self,
        color: ColorMode,
        delay: &mut DELAY,
    ) -> DriverResult<St7701s<IFACE, RST, BUF>, IFACE, RST, S>
    where
        DELAY: DelayNs,
    {
        let mut driver = St7701s {
            interface: self.interface,
            reset: self.reset,
            config: self.config,
            buffer: self.buffer,
        };
        driver.reset.reset().map_err(DriverError::ResetError)?;
        run_init(&mut driver.interface, self.init_commands, delay, color)
            .map_err(DriverError::InterfaceError)?;
        Ok(driver)
    }
}

impl<IFACE, RST> St7701sBuilder<IFACE, RST, ()>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    /// Build a control-only driver instance (no `DrawTarget`).
    pub fn build<DELAY>(
        self,
        color: ColorMode,
        delay: &mut DELAY,
    ) -> DriverResult<St7701s<IFACE, RST>, IFACE, RST>
    where
        DELAY: DelayNs,
    {
        self.init(color, delay)
    }
}

fn run_init<IFACE: ControllerInterface, DELAY: DelayNs>(
    interface: &mut IFACE,
    init_commands: Option<&[InitCommand]>,
    delay: &mut DELAY,
    color: ColorMode,
) -> Result<(), IFACE::Error> {
    let colmod = [color.colmod_param()];
    // Everything else keeps the values the reset loads from NVM.
    let default: [(u8, &[u8], u16); 5] = [
        (commands::SWRESET, &[], 120),
        (commands::MADCTL, &[0x00], 0),
        (commands::COLMOD, &colmod, 0),
        (commands::SLPOUT, &[], 120),
        (commands::DISPON, &[], 0),
    ];
    for &(cmd, data, delay_ms) in init_commands.unwrap_or(&default) {
        if data.is_empty() {
            interface.send_command(cmd)?;
        } else {
            interface.send_command_with_data(cmd, data)?;
        }
        if delay_ms > 0 {
            delay.delay_ms(delay_ms as u32);
        }
    }
    Ok(())
}

impl<IFACE, RST> St7701s<IFACE, RST>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    /// Create a builder.
    ///
    /// ```ignore
    /// let panel = St7701s::builder(iface, reset, size)
    ///     .build(ColorMode::Rgb565, &mut delay)?;
    /// ```
    pub fn builder(
        interface: IFACE,
        reset: RST,
        config: DisplaySize,
    ) -> St7701sBuilder<IFACE, RST> {
        St7701sBuilder {
            interface,
            reset,
            config,
            init_commands: None,
            buffer: (),
        }
    }
}

// ---------------------------------------------------------------------------
// Methods available on ALL variants
// ---------------------------------------------------------------------------

impl<IFACE, RST, BUF> St7701s<IFACE, RST, BUF>
where
    IFACE: ControllerInterface,
    RST: ResetInterface,
{
    /// Mutable access to the underlying command interface.
    pub fn interface_mut(&mut self) -> &mut IFACE {
        &mut self.interface
    }

    /// Hardware reset via the [`ResetInterface`]. The controller then needs
    /// its init sequence again.
    pub fn hard_reset(&mut self) -> DriverResult<(), IFACE, RST> {
        self.reset.reset().map_err(DriverError::ResetError)
    }

    /// Send a command with no parameters.
    pub fn send_command(&mut self, cmd: u8) -> DriverResult<(), IFACE, RST> {
        self.interface
            .send_command(cmd)
            .map_err(DriverError::InterfaceError)
    }

    /// Send a command with its parameters.
    pub fn send_command_with_data(&mut self, cmd: u8, data: &[u8]) -> DriverResult<(), IFACE, RST> {
        self.interface
            .send_command_with_data(cmd, data)
            .map_err(DriverError::InterfaceError)
    }

    /// Enter sleep mode. Keep the RGB signals running for two more frames.
    pub fn sleep_in<DELAY: DelayNs>(&mut self, delay: &mut DELAY) -> DriverResult<(), IFACE, RST> {
        self.send_command(commands::SLPIN)?;
        delay.delay_ms(120);
        Ok(())
    }

    /// Exit sleep mode. The RGB signals must already be running.
    pub fn sleep_out<DELAY: DelayNs>(&mut self, delay: &mut DELAY) -> DriverResult<(), IFACE, RST> {
        self.send_command(commands::SLPOUT)?;
        delay.delay_ms(120);
        Ok(())
    }

    /// Turn display off.
    pub fn display_off(&mut self) -> DriverResult<(), IFACE, RST> {
        self.send_command(commands::DISPOFF)
    }

    /// Turn display on.
    pub fn display_on(&mut self) -> DriverResult<(), IFACE, RST> {
        self.send_command(commands::DISPON)
    }

    /// Invert the panel's colors, or stop inverting them.
    pub fn set_inverted(&mut self, inverted: bool) -> DriverResult<(), IFACE, RST> {
        self.send_command(if inverted {
            commands::INVON
        } else {
            commands::INVOFF
        })
    }

    /// Set MADCTL ([`MADCTL_ML`](commands::MADCTL_ML) and
    /// [`MADCTL_BGR`](commands::MADCTL_BGR)).
    pub fn set_madctl(&mut self, value: u8) -> DriverResult<(), IFACE, RST> {
        self.send_command_with_data(commands::MADCTL, &[value])
    }

    /// Get the configured display size.
    pub fn size(&self) -> DisplaySize {
        self.config
    }
}
