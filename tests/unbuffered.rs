//! Drawing without a framebuffer must leave the same picture as the buffered
//! mode does.
#![cfg(feature = "embedded-graphics")]

use std::cell::RefCell;
use std::convert::Infallible;
use std::rc::Rc;

use embedded_graphics::mono_font::{MonoTextStyle, ascii::FONT_6X10};
use embedded_graphics::pixelcolor::{Rgb565, Rgb888};
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, Line, PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use st7701s::{
    Buffered, ColorMode, ControllerInterface, DisplaySize, DriverError, Framebuffer, NoReset,
    ScanoutInterface, St7701s, St7701sColor, Unbuffered,
};

struct Commands(Rc<RefCell<Vec<&'static str>>>);

impl ControllerInterface for Commands {
    type Error = Infallible;

    fn send_command(&mut self, _: u8) -> Result<(), Infallible> {
        self.0.borrow_mut().push("command");
        Ok(())
    }

    fn send_command_with_data(&mut self, _: u8, _: &[u8]) -> Result<(), Infallible> {
        self.send_command(0)
    }
}

struct NoDelay;

impl embedded_hal::delay::DelayNs for NoDelay {
    fn delay_ns(&mut self, _: u32) {}
}

/// The host's own frame, checking that every write is one it may receive.
#[derive(Default)]
struct Host {
    frame: Vec<u8>,
    width: usize,
    bpp: usize,
    writes: usize,
    /// Fail once this many writes have been accepted.
    fail_after: Option<usize>,
    fail_start: bool,
    log: Rc<RefCell<Vec<&'static str>>>,
}

impl Host {
    fn new<C: St7701sColor>(width: u16, height: u16) -> Self {
        let bpp = C::BYTES_PER_PIXEL;
        Self {
            frame: vec![0; width as usize * height as usize * bpp],
            width: width as usize,
            bpp,
            ..Default::default()
        }
    }
}

impl ScanoutInterface for Host {
    type Error = &'static str;

    fn start(&mut self) -> Result<(), Self::Error> {
        self.log.borrow_mut().push("start");
        if self.fail_start {
            Err("start")
        } else {
            Ok(())
        }
    }

    fn write(&mut self, x: u16, y: u16, pixels: &[u8]) -> Result<(), Self::Error> {
        if self.fail_after == Some(self.writes) {
            return Err("write");
        }
        self.writes += 1;
        assert!(!pixels.is_empty() && pixels.len().is_multiple_of(self.bpp));
        assert!(x as usize + pixels.len() / self.bpp <= self.width);
        let start = (y as usize * self.width + x as usize) * self.bpp;
        self.frame[start..start + pixels.len()].copy_from_slice(pixels);
        Ok(())
    }
}

struct Discard;

impl ScanoutInterface for Discard {
    type Error = Infallible;
    fn start(&mut self) -> Result<(), Infallible> {
        Ok(())
    }
    fn write(&mut self, _: u16, _: u16, _: &[u8]) -> Result<(), Infallible> {
        Ok(())
    }
}

// Wider than the driver writes at once.
const W: u16 = 480;
const H: u16 = 40;
const FB: usize = W as usize * H as usize * 3;

type Direct<C> = St7701s<Commands, NoReset, Unbuffered<Host, C>>;
type Reference<C> = St7701s<Commands, NoReset, Buffered<Discard, C>>;

fn direct<C: St7701sColor>(host: Host) -> Result<Direct<C>, &'static str> {
    St7701s::builder(Commands(host.log.clone()), NoReset, DisplaySize::new(W, H))
        .unbuffered::<C, _>(host)
        .build(ColorMode::Rgb565, &mut NoDelay)
        .map_err(|e| match e {
            DriverError::ScanoutError(e) => e,
            _ => "other",
        })
}

/// Draw on both, and compare the pictures.
macro_rules! same {
    ($color:ty, |$d:ident| $draw:expr) => {{
        let mut unbuffered = direct::<$color>(Host::new::<$color>(W, H)).unwrap();
        let mut buffered: Reference<$color> =
            St7701s::builder(Commands(Rc::default()), NoReset, DisplaySize::new(W, H))
                .buffered::<$color, _>(Framebuffer::heap::<FB>(), Discard)
                .build(ColorMode::Rgb565, &mut NoDelay)
                .unwrap();
        {
            let $d = &mut unbuffered;
            $draw.unwrap();
        }
        {
            let $d = &mut buffered;
            $draw.unwrap();
        }
        let frame = &unbuffered.scanout_mut().frame;
        assert!(frame.iter().any(|&b| b != 0), "drew nothing");
        assert!(
            *frame == buffered.framebuffer()[..frame.len()],
            "{} differs",
            stringify!($draw)
        );
    }};
}

/// A rectangle over each edge, and one inside, narrow and wide.
fn areas() -> Vec<Rectangle> {
    let mut areas = Vec::new();
    for (x, w) in [
        (-7, 20),
        (-7, 600),
        (3, 1),
        (5, 192),
        (5, 193),
        (0, 480),
        (470, 30),
    ] {
        for (y, h) in [(-3, 10), (-3, 60), (4, 3), (35, 9)] {
            areas.push(Rectangle::new(Point::new(x, y), Size::new(w, h)));
        }
    }
    areas
}

fn color565(i: usize) -> Rgb565 {
    Rgb565::new(i as u8 & 31, (i / 7) as u8 & 63, (i / 3) as u8 & 31)
}

fn color888(i: usize) -> Rgb888 {
    Rgb888::new(i as u8, (i / 7) as u8, (i / 3) as u8)
}

#[test]
fn fills_match_the_buffered_mode() {
    for area in areas() {
        let count = (area.size.width * area.size.height) as usize;
        same!(Rgb565, |d| d.fill_solid(&area, Rgb565::new(3, 9, 27)));
        same!(Rgb888, |d| d.fill_solid(&area, Rgb888::new(3, 99, 200)));
        same!(Rgb565, |d| d
            .fill_contiguous(&area, (1..=count).map(color565)));
        same!(Rgb888, |d| d
            .fill_contiguous(&area, (1..=count).map(color888)));
    }
    same!(Rgb565, |d| d.clear(Rgb565::CSS_ORANGE));
    same!(Rgb888, |d| d.clear(Rgb888::CSS_ORANGE));
}

#[test]
fn too_few_colors_draw_the_pixels_they_cover() {
    let area = Rectangle::new(Point::new(-2, 1), Size::new(490, 4));
    for count in [3, 100, 191, 192, 193, 194, 195, 490, 700, 1500] {
        same!(Rgb565, |d| d
            .fill_contiguous(&area, (1..=count).map(color565)));
    }
}

#[test]
fn shapes_and_text_match_the_buffered_mode() {
    same!(Rgb565, |d| Circle::new(Point::new(-9, -9), 45)
        .into_styled(PrimitiveStyle::with_stroke(Rgb565::RED, 3))
        .draw(d));
    same!(Rgb565, |d| Line::new(
        Point::new(-5, 50),
        Point::new(500, -4)
    )
    .into_styled(PrimitiveStyle::with_stroke(Rgb565::GREEN, 2))
    .draw(d));
    let style = MonoTextStyle::new(&FONT_6X10, Rgb888::CYAN);
    same!(Rgb888, |d| Text::new(
        "off the edge",
        Point::new(440, 6),
        style
    )
    .draw(d));
}

#[test]
fn drawing_off_the_display_writes_nothing() {
    let mut d = direct::<Rgb565>(Host::new::<Rgb565>(W, H)).unwrap();
    for at in [Point::new(-20, 0), Point::new(480, 0), Point::new(0, 40)] {
        let area = Rectangle::new(at, Size::new(20, 20));
        d.fill_solid(&area, Rgb565::WHITE).unwrap();
        d.fill_contiguous(&area, [Rgb565::WHITE; 400]).unwrap();
        d.draw_iter([Pixel(at, Rgb565::WHITE)]).unwrap();
    }
    d.fill_solid(&Rectangle::zero(), Rgb565::WHITE).unwrap();
    assert_eq!(d.scanout_mut().writes, 0);
}

#[test]
fn frames_start_after_the_init_sequence() {
    let host = Host::new::<Rgb565>(W, H);
    let log = host.log.clone();
    direct::<Rgb565>(host).unwrap();
    let log = log.borrow();
    assert!(log.len() > 1);
    assert_eq!(log.iter().position(|&c| c == "start"), Some(log.len() - 1));
}

#[test]
fn failures_reach_the_caller() {
    let mut host = Host::new::<Rgb565>(W, H);
    host.fail_start = true;
    assert_eq!(direct::<Rgb565>(host).err(), Some("start"));

    let mut host = Host::new::<Rgb565>(W, H);
    host.fail_after = Some(2);
    let mut d = direct::<Rgb565>(host).unwrap();
    assert_eq!(d.clear(Rgb565::RED), Err("write"));
    assert_eq!(
        d.fill_contiguous(&d.bounding_box(), [Rgb565::RED]),
        Err("write")
    );
    assert_eq!(
        d.draw_iter([Pixel(Point::zero(), Rgb565::RED)]),
        Err("write")
    );
}

#[test]
fn an_empty_display_is_rejected_before_the_panel_is_touched() {
    let host = Host::default();
    let log = host.log.clone();
    let result = St7701s::builder(Commands(log.clone()), NoReset, DisplaySize::new(0, 8))
        .unbuffered::<Rgb565, _>(host)
        .build(ColorMode::Rgb565, &mut NoDelay);
    assert!(matches!(result, Err(DriverError::InvalidConfiguration(_))));
    assert!(log.borrow().is_empty());
}
