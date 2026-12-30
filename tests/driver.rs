#![cfg(feature = "embedded-graphics")]

use std::cell::RefCell;
use std::rc::Rc;

use embedded_graphics::pixelcolor::{Rgb565, Rgb888};
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics_readback::ReadbackTarget;
use st7701s::{
    Area, Buffered, ColorMode, ControllerInterface, DisplaySize, DriverError, Framebuffer,
    InitCommand, NoReset, ResetInterface, ScanoutInterface, St7701s, St7701sColor, commands,
    framebuffer_size,
};

// ---------------------------------------------------------------------------
// Mocks that record, in one log, everything the driver does
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Call {
    Reset,
    Command(u8, Vec<u8>),
    DelayMs(u32),
    Start,
    Present(Area),
}

type Log = Rc<RefCell<Vec<Call>>>;

struct Interface(Log);

impl ControllerInterface for Interface {
    type Error = ();

    fn send_command(&mut self, cmd: u8) -> Result<(), ()> {
        self.send_command_with_data(cmd, &[])
    }

    fn send_command_with_data(&mut self, cmd: u8, data: &[u8]) -> Result<(), ()> {
        self.0.borrow_mut().push(Call::Command(cmd, data.to_vec()));
        Ok(())
    }
}

struct Reset(Log);

impl ResetInterface for Reset {
    type Error = ();

    fn reset(&mut self) -> Result<(), ()> {
        self.0.borrow_mut().push(Call::Reset);
        Ok(())
    }
}

struct Delay(Log);

impl embedded_hal::delay::DelayNs for Delay {
    fn delay_ns(&mut self, ns: u32) {
        self.0.borrow_mut().push(Call::DelayMs(ns / 1_000_000));
    }

    fn delay_ms(&mut self, ms: u32) {
        self.0.borrow_mut().push(Call::DelayMs(ms));
    }
}

/// A panel that has only what is written to it, as a real scan-out does.
struct Panel {
    log: Log,
    shown: Rc<RefCell<Vec<u8>>>,
    bpp: usize,
    width: usize,
    fail: Rc<RefCell<bool>>,
    /// Column, row and pixels of each write since the last flush.
    written: Vec<(u16, u16, usize)>,
}

impl ScanoutInterface for Panel {
    type Error = &'static str;

    fn start(&mut self) -> Result<(), Self::Error> {
        self.log.borrow_mut().push(Call::Start);
        if *self.fail.borrow() {
            return Err("start");
        }
        Ok(())
    }

    fn write(&mut self, x: u16, y: u16, pixels: &[u8]) -> Result<(), Self::Error> {
        if *self.fail.borrow() {
            return Err("write");
        }
        let start = (y as usize * self.width + x as usize) * self.bpp;
        self.shown.borrow_mut()[start..start + pixels.len()].copy_from_slice(pixels);
        self.written.push((x, y, pixels.len() / self.bpp));
        Ok(())
    }

    fn end_frame(&mut self, area: Area) -> Result<(), Self::Error> {
        // Each row of the area once, and nothing else.
        let rows = area.y..area.y + area.height;
        let want: Vec<_> = rows.map(|y| (area.x, y, area.width as usize)).collect();
        assert_eq!(std::mem::take(&mut self.written), want);
        self.log.borrow_mut().push(Call::Present(area));
        Ok(())
    }
}

type Display<C = Rgb565> = St7701s<Interface, Reset, Buffered<Panel, C>>;

struct Rig {
    log: Log,
    shown: Rc<RefCell<Vec<u8>>>,
    fail: Rc<RefCell<bool>>,
}

impl Rig {
    fn new() -> Self {
        Self {
            log: Rc::default(),
            shown: Rc::default(),
            fail: Rc::default(),
        }
    }

    fn panel(&self, width: u16, height: u16, bpp: usize) -> Panel {
        *self.shown.borrow_mut() = vec![0; width as usize * height as usize * bpp];
        Panel {
            log: self.log.clone(),
            shown: self.shown.clone(),
            fail: self.fail.clone(),
            bpp,
            width: width as usize,
            written: Vec::new(),
        }
    }

    #[allow(clippy::type_complexity)]
    fn build<C: St7701sColor, const FB: usize>(
        &self,
        width: u16,
        height: u16,
    ) -> Result<Display<C>, DriverError<(), (), &'static str>> {
        St7701s::builder(
            Interface(self.log.clone()),
            Reset(self.log.clone()),
            DisplaySize::new(width, height),
        )
        .buffered::<C, _>(
            Framebuffer::heap::<FB>(),
            self.panel(width, height, C::BYTES_PER_PIXEL),
        )
        .build(ColorMode::Rgb666, &mut Delay(self.log.clone()))
    }
}

const FRAME: usize = 8 * 6 * 2;

/// An 8x6 display and its rig, with the log cleared after init.
fn display_8x6() -> (Display, Rig) {
    let rig = Rig::new();
    let display = rig
        .build::<Rgb565, FRAME>(8, 6)
        .unwrap_or_else(|_| panic!());
    rig.log.borrow_mut().clear();
    (display, rig)
}

fn present(x: u16, y: u16, width: u16, height: u16) -> Call {
    Call::Present(Area {
        x,
        y,
        width,
        height,
    })
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

#[test]
fn bank_selection() {
    assert_eq!(commands::CND2BKXSEL, 0xFF);
    assert_eq!(commands::COMMAND1, [0x77, 0x01, 0x00, 0x00, 0x00]);
    assert_eq!(commands::bank(0), [0x77, 0x01, 0x00, 0x00, 0x10]);
    assert_eq!(commands::bank(1), [0x77, 0x01, 0x00, 0x00, 0x11]);
    assert_eq!(commands::bank(3), [0x77, 0x01, 0x00, 0x00, 0x13]);
}

#[test]
fn command_values() {
    assert_eq!(commands::SWRESET, 0x01);
    assert_eq!(commands::SLPIN, 0x10);
    assert_eq!(commands::SLPOUT, 0x11);
    assert_eq!(commands::INVOFF, 0x20);
    assert_eq!(commands::INVON, 0x21);
    assert_eq!(commands::DISPOFF, 0x28);
    assert_eq!(commands::DISPON, 0x29);
    assert_eq!(commands::MADCTL, 0x36);
    assert_eq!(commands::COLMOD, 0x3A);
    // The same code is a different register in each bank.
    assert_eq!(commands::bk0::PVGAMCTRL, commands::bk1::VRHS);
    assert_eq!(commands::bk0::LNESET, 0xC0);
    assert_eq!(commands::bk0::PORCTRL, commands::bk1::SPD1);
}

#[test]
fn colmod_params() {
    assert_eq!(ColorMode::Rgb565.colmod_param(), 0x50);
    assert_eq!(ColorMode::Rgb666.colmod_param(), 0x60);
    assert_eq!(ColorMode::Rgb888.colmod_param(), 0x70);
}

#[test]
fn control_methods_send_their_commands() {
    let log = Log::default();
    let mut panel = St7701s::builder(
        Interface(log.clone()),
        Reset(log.clone()),
        DisplaySize::new(8, 6),
    )
    .build(ColorMode::Rgb565, &mut Delay(log.clone()))
    .unwrap();
    log.borrow_mut().clear();
    let mut delay = Delay(log.clone());
    panel.sleep_in(&mut delay).unwrap();
    panel.sleep_out(&mut delay).unwrap();
    panel.display_off().unwrap();
    panel.display_on().unwrap();
    panel.set_inverted(true).unwrap();
    panel.set_inverted(false).unwrap();
    panel.set_madctl(commands::MADCTL_BGR).unwrap();
    panel.hard_reset().unwrap();
    let cmd = |c| Call::Command(c, vec![]);
    assert_eq!(
        *log.borrow(),
        [
            cmd(0x10),
            Call::DelayMs(120),
            cmd(0x11),
            Call::DelayMs(120),
            cmd(0x28),
            cmd(0x29),
            cmd(0x21),
            cmd(0x20),
            Call::Command(0x36, vec![0x08]),
            Call::Reset,
        ]
    );
}

// ---------------------------------------------------------------------------
// Init
// ---------------------------------------------------------------------------

#[test]
fn default_init_then_scan_out() {
    let rig = Rig::new();
    assert!(rig.build::<Rgb565, FRAME>(8, 6).is_ok());
    assert_eq!(
        *rig.log.borrow(),
        [
            Call::Reset,
            Call::Command(0x01, vec![]),
            Call::DelayMs(120),
            Call::Command(0x36, vec![0x00]),
            Call::Command(0x3A, vec![0x60]),
            Call::Command(0x11, vec![]),
            Call::DelayMs(120),
            Call::Command(0x29, vec![]),
            Call::Start,
        ]
    );
}

#[test]
fn custom_init_replaces_the_default() {
    static INIT: &[InitCommand] = &[
        (0xFF, &commands::bank(0), 0),
        (0x11, &[], 100),
        (0x29, &[], 0),
    ];
    let log = Log::default();
    let panel = St7701s::builder(Interface(log.clone()), NoReset, DisplaySize::new(8, 6))
        .with_init_commands(INIT)
        .build(ColorMode::Rgb565, &mut Delay(log.clone()))
        .unwrap();
    assert_eq!(panel.size(), DisplaySize::new(8, 6));
    assert_eq!(
        *log.borrow(),
        [
            Call::Command(0xFF, vec![0x77, 0x01, 0x00, 0x00, 0x10]),
            Call::Command(0x11, vec![]),
            Call::DelayMs(100),
            Call::Command(0x29, vec![]),
        ]
    );
}

#[test]
fn build_rejects_bad_sizes_before_touching_the_panel() {
    let rig = Rig::new();
    for result in [
        rig.build::<Rgb565, { FRAME - 1 }>(8, 6),
        rig.build::<Rgb565, FRAME>(0, 6),
        rig.build::<Rgb565, FRAME>(8, 0),
    ] {
        assert!(matches!(result, Err(DriverError::InvalidConfiguration(_))));
    }
    // Big enough at two bytes per pixel, but not at three.
    assert!(matches!(
        rig.build::<Rgb888, FRAME>(8, 6),
        Err(DriverError::InvalidConfiguration(_))
    ));
    assert!(rig.log.borrow().is_empty());
}

#[test]
fn build_reports_a_scan_out_that_does_not_start() {
    let rig = Rig::new();
    *rig.fail.borrow_mut() = true;
    assert!(matches!(
        rig.build::<Rgb565, FRAME>(8, 6),
        Err(DriverError::ScanoutError("start"))
    ));
}

// ---------------------------------------------------------------------------
// Colors
// ---------------------------------------------------------------------------

#[test]
fn pixels_are_little_endian() {
    let mut px = [0u8; 2];
    Rgb565::RED.encode(&mut px);
    assert_eq!(px, [0x00, 0xF8]);
    Rgb565::BLUE.encode(&mut px);
    assert_eq!(px, [0x1F, 0x00]);
    let mut px = [0u8; 3];
    Rgb888::new(1, 2, 3).encode(&mut px);
    assert_eq!(px, [3, 2, 1]);
}

#[test]
fn decode_inverts_encode() {
    for raw in 0..=u16::MAX {
        let color = Rgb565::from(embedded_graphics::pixelcolor::raw::RawU16::new(raw));
        let mut px = [0u8; 2];
        color.encode(&mut px);
        assert_eq!(Rgb565::decode(&px), color);
    }
    let color = Rgb888::new(1, 2, 3);
    let mut px = [0u8; 3];
    color.encode(&mut px);
    assert_eq!(Rgb888::decode(&px), color);
}

#[test]
fn framebuffer_sizes() {
    let size = DisplaySize::new(480, 480);
    assert_eq!(framebuffer_size::<Rgb565>(size), 460_800);
    assert_eq!(framebuffer_size::<Rgb888>(size), 691_200);
}

// ---------------------------------------------------------------------------
// Flushing
// ---------------------------------------------------------------------------

#[test]
fn flush_presents_only_what_changed_and_only_once() {
    let (mut display, rig) = display_8x6();
    display.flush().unwrap();
    assert!(rig.log.borrow().is_empty());

    let area = Rectangle::new(Point::new(3, 1), Size::new(2, 4));
    display.fill_solid(&area, Rgb565::RED).unwrap();
    assert!(!display.is_clean());
    display.flush().unwrap();
    assert!(display.is_clean());
    display.flush().unwrap();
    assert_eq!(*rig.log.borrow(), [present(3, 1, 2, 4)]);
}

#[test]
fn draws_expand_the_dirty_rectangle() {
    let (mut display, rig) = display_8x6();
    display
        .draw_iter([
            Pixel(Point::new(5, 3), Rgb565::RED),
            Pixel(Point::new(9, 0), Rgb565::RED),
        ])
        .unwrap();
    let area = Rectangle::new(Point::new(3, -1), Size::new(1, 2));
    display.fill_solid(&area, Rgb565::RED).unwrap();
    let area = Rectangle::new(Point::new(2, 4), Size::new(2, 1));
    display.fill_contiguous(&area, [Rgb565::RED; 2]).unwrap();
    display.flush().unwrap();
    assert_eq!(*rig.log.borrow(), [present(2, 0, 4, 5)]);
}

#[test]
fn a_failed_flush_is_tried_again() {
    let (mut display, rig) = display_8x6();
    display.clear(Rgb565::RED).unwrap();
    *rig.fail.borrow_mut() = true;
    assert_eq!(display.flush(), Err("write"));
    assert!(!display.is_clean());
    *rig.fail.borrow_mut() = false;
    display.flush().unwrap();
    assert_eq!(*rig.log.borrow(), [present(0, 0, 8, 6)]);
}

#[test]
fn full_flush_presents_everything() {
    let (mut display, rig) = display_8x6();
    display.full_flush().unwrap();
    assert!(display.is_clean());
    assert_eq!(*rig.log.borrow(), [present(0, 0, 8, 6)]);
}

#[test]
fn mark_dirty_clips_to_the_display() {
    let (mut display, rig) = display_8x6();
    display.mark_dirty(6, 9);
    display.mark_dirty(500, 600);
    display.mark_dirty(3, 2);
    assert!(display.is_clean());
    display.framebuffer_mut()[4 * 16] = 0xFF;
    display.mark_dirty(4, u16::MAX);
    display.flush().unwrap();
    assert_eq!(*rig.log.borrow(), [present(0, 4, 8, 2)]);
    assert_eq!(rig.shown.borrow()[4 * 16], 0xFF);
}

#[test]
fn a_larger_framebuffer_presents_and_clears_one_frame() {
    let rig = Rig::new();
    let mut display = rig
        .build::<Rgb565, { FRAME + 32 }>(8, 6)
        .unwrap_or_else(|_| panic!());
    display.clear(Rgb565::WHITE).unwrap();
    display.flush().unwrap();
    assert_eq!(rig.shown.borrow().len(), FRAME);
    assert!(display.framebuffer()[FRAME..].iter().all(|&b| b == 0));
}

/// Random draws, flushed now and then: the panel, which only copies what it is
/// told to, must end up with the framebuffer, and both with what a plain model
/// of the same draws has.
#[test]
fn the_panel_shows_what_was_drawn() {
    let mut seed = 1u32;
    let mut next = |n: i32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as i32 % n
    };
    for _ in 0..300 {
        let (mut display, rig) = display_8x6();
        display.full_flush().unwrap();
        let mut model = [Rgb565::BLACK; 48];
        let mut set = |p: Point, c| {
            if (0..8).contains(&p.x) && (0..6).contains(&p.y) {
                model[(p.y * 8 + p.x) as usize] = c;
            }
        };
        for _ in 0..12 {
            let area = Rectangle::new(
                Point::new(next(16) - 6, next(14) - 6),
                Size::new(next(12) as u32, next(10) as u32),
            );
            let color = |i: usize| Rgb565::new(i as u8 % 32, 7, 3);
            match next(3) {
                0 => {
                    let c = color(next(32) as usize);
                    display.fill_solid(&area, c).unwrap();
                    area.points().for_each(|p| set(p, c));
                }
                1 => {
                    // Sometimes fewer colors than the area has pixels.
                    let n = next(120) as usize;
                    display.fill_contiguous(&area, (0..n).map(color)).unwrap();
                    for (i, p) in area.points().take(n).enumerate() {
                        set(p, color(i));
                    }
                }
                _ => {
                    let p = area.top_left;
                    display.draw_iter([Pixel(p, color(5))]).unwrap();
                    set(p, color(5));
                }
            }
            if next(3) == 0 {
                display.flush().unwrap();
            }
        }
        display.flush().unwrap();
        assert_eq!(*rig.shown.borrow(), display.framebuffer());
        for (i, want) in model.iter().enumerate() {
            let p = Point::new(i as i32 % 8, i as i32 / 8);
            assert_eq!(display.read_pixel(p), Some(*want), "{p:?}");
        }
    }
}

// ---------------------------------------------------------------------------
// Drawing past the edges
// ---------------------------------------------------------------------------

#[test]
fn invisible_areas_are_ignored() {
    let size = Size::new(5, 5);
    for area in [
        Rectangle::new(Point::new(-10, 1), size),
        Rectangle::new(Point::new(1, -10), size),
        Rectangle::new(Point::new(10, 1), size),
        Rectangle::new(Point::new(1, 10), size),
        Rectangle::new(Point::zero(), Size::zero()),
    ] {
        let (mut display, _) = display_8x6();
        display.fill_solid(&area, Rgb565::RED).unwrap();
        display.fill_contiguous(&area, [Rgb565::RED; 25]).unwrap();
        assert!(display.is_clean(), "{area:?}");
        assert!(display.framebuffer().iter().all(|&b| b == 0), "{area:?}");
    }
}

#[test]
fn draws_embedded_graphics_primitives_and_reads_them_back() {
    let (mut display, _) = display_8x6();
    let area = Rectangle::new(Point::new(2, 2), Size::new(3, 2));
    area.into_styled(PrimitiveStyle::with_fill(Rgb565::GREEN))
        .draw(&mut display)
        .unwrap();
    let mut out = [Rgb565::BLACK; 6];
    assert_eq!(display.read_area(&area, &mut out), 6);
    assert_eq!(out, [Rgb565::GREEN; 6]);
    assert_eq!(display.read_pixel(Point::new(1, 2)), Some(Rgb565::BLACK));
    assert_eq!(display.read_pixel(Point::new(8, 2)), None);
}

#[test]
fn three_byte_pixels() {
    let rig = Rig::new();
    let mut display = rig
        .build::<Rgb888, { 8 * 6 * 3 }>(8, 6)
        .unwrap_or_else(|_| panic!());
    let area = Rectangle::new(Point::new(7, 5), Size::new(3, 3));
    display.fill_solid(&area, Rgb888::RED).unwrap();
    display.flush().unwrap();
    assert_eq!(rig.log.borrow().last(), Some(&present(7, 5, 1, 1)));
    assert_eq!(rig.shown.borrow()[47 * 3..], [0, 0, 0xFF]);
}
