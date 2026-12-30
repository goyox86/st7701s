//! Drawing in the host's back frame and swapping.
#![cfg(feature = "embedded-graphics")]

use std::cell::Cell;
use std::convert::Infallible;
use std::rc::Rc;

use embedded_graphics::pixelcolor::{Rgb565, Rgb888};
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;
use embedded_graphics_readback::ReadbackTarget;
use st7701s::{
    ColorMode, ControllerInterface, DisplaySize, DoubleBuffered, DriverError, NoReset, St7701s,
    St7701sColor, SwapInterface,
};

struct Commands(Rc<Cell<usize>>);

impl ControllerInterface for Commands {
    type Error = Infallible;

    fn send_command(&mut self, _: u8) -> Result<(), Infallible> {
        self.0.set(self.0.get() + 1);
        Ok(())
    }

    fn send_command_with_data(&mut self, cmd: u8, _: &[u8]) -> Result<(), Infallible> {
        self.send_command(cmd)
    }
}

struct NoDelay;

impl embedded_hal::delay::DelayNs for NoDelay {
    fn delay_ns(&mut self, _: u32) {}
}

struct Host {
    frames: [Vec<u8>; 2],
    front: usize,
    swaps: usize,
    started: bool,
    fail: bool,
}

impl Host {
    /// Frames that start out different, and neither of them black.
    fn new(front: usize, back: usize) -> Self {
        Self {
            frames: [vec![0xA5; front], vec![0x5A; back]],
            front: 0,
            swaps: 0,
            started: false,
            fail: false,
        }
    }
}

impl SwapInterface for Host {
    type Error = &'static str;

    fn start(&mut self) -> Result<(), Self::Error> {
        if self.fail {
            return Err("start");
        }
        self.started = true;
        Ok(())
    }

    fn frames(&self) -> (&[u8], &[u8]) {
        (&self.frames[self.front], &self.frames[self.front ^ 1])
    }

    fn frames_mut(&mut self) -> (&[u8], &mut [u8]) {
        let [a, b] = &mut self.frames;
        if self.front == 0 { (a, b) } else { (b, a) }
    }

    fn swap(&mut self) -> Result<(), Self::Error> {
        if self.fail {
            return Err("swap");
        }
        self.front ^= 1;
        self.swaps += 1;
        Ok(())
    }
}

const W: u16 = 8;
const H: u16 = 6;
const PIXELS: usize = W as usize * H as usize;

type Display<C> = St7701s<Commands, NoReset, DoubleBuffered<Host, C>>;

fn build<C: St7701sColor>(
    host: Host,
    size: DisplaySize,
    commands: &Rc<Cell<usize>>,
) -> Result<Display<C>, DriverError<Infallible, Infallible, &'static str>> {
    St7701s::builder(Commands(commands.clone()), NoReset, size)
        .double_buffered::<C, _>(host)
        .build(ColorMode::Rgb565, &mut NoDelay)
}

fn display<C: St7701sColor>() -> Display<C> {
    let frame = PIXELS * C::BYTES_PER_PIXEL;
    // One frame larger than the display, as an aligned one can be.
    let host = Host::new(frame, frame + 16);
    build(host, DisplaySize::new(W, H), &Rc::default()).unwrap_or_else(|_| panic!())
}

fn decode<C: St7701sColor>(frame: &[u8]) -> Vec<C> {
    let frame = &frame[..PIXELS * C::BYTES_PER_PIXEL];
    frame.chunks(C::BYTES_PER_PIXEL).map(C::decode).collect()
}

fn random_draws<C: St7701sColor + PartialEq + std::fmt::Debug>(color: fn(i32) -> C) {
    let mut seed = 1u32;
    let mut next = |n: i32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as i32 % n
    };
    for _ in 0..200 {
        let mut d = display::<C>();
        let mut model = decode::<C>(d.framebuffer());
        let mut shown = model.clone();
        for _ in 0..40 {
            let mut set = |p: Point, c| {
                if (0..W as i32).contains(&p.x) && (0..H as i32).contains(&p.y) {
                    model[(p.y * W as i32 + p.x) as usize] = c;
                }
            };
            let area = Rectangle::new(
                Point::new(next(16) - 6, next(14) - 6),
                Size::new(next(12) as u32, next(10) as u32),
            );
            let c = color(next(200));
            match next(6) {
                0 => {
                    d.fill_solid(&area, c).unwrap();
                    area.points().for_each(|p| set(p, c));
                }
                1 => {
                    // Sometimes fewer colors than the area has pixels.
                    let n = next(120);
                    d.fill_contiguous(&area, (0..n).map(color)).unwrap();
                    for (i, p) in area.points().take(n as usize).enumerate() {
                        set(p, color(i as i32));
                    }
                }
                2 => {
                    d.draw_iter([Pixel(area.top_left, c)]).unwrap();
                    set(area.top_left, c);
                }
                3 if next(3) == 0 => {
                    d.clear(c).unwrap();
                    d.bounding_box().points().for_each(|p| set(p, c));
                }
                4 => d.mark_dirty(next(8) as u16, next(8) as u16),
                _ => {
                    d.flush().unwrap();
                    assert!(d.is_clean());
                    shown = model.clone();
                }
            }
            // A drawing is seen only once flushed, but read back at once.
            assert_eq!(decode::<C>(d.scanout_mut().frames().0), shown);
            assert_eq!(decode::<C>(d.framebuffer()), model);
            let mut out = model.clone();
            out.reverse();
            assert_eq!(d.read_area(&d.bounding_box(), &mut out), PIXELS);
            assert_eq!(out, model);
            assert_eq!(d.read_pixel(Point::new(7, 5)), model.last().copied());
        }
    }
}

#[test]
fn drawings_accumulate_across_swaps() {
    random_draws(|i| Rgb565::new(i as u8 & 31, 7, 3));
    random_draws(|i| Rgb888::new(i as u8, 7, 3));
}

#[test]
fn a_flush_swaps_once_and_only_after_a_draw() {
    let mut d = display::<Rgb565>();
    assert!(d.scanout_mut().started);
    d.flush().unwrap();
    assert_eq!(d.scanout_mut().swaps, 0);
    d.draw_iter([Pixel(Point::zero(), Rgb565::RED)]).unwrap();
    d.flush().unwrap();
    d.flush().unwrap();
    assert_eq!(d.scanout_mut().swaps, 1);
    d.full_flush().unwrap();
    assert_eq!(d.scanout_mut().swaps, 2);
    assert_eq!(d.read_pixel(Point::zero()), Some(Rgb565::RED));
}

#[test]
fn direct_writes_are_shown() {
    let mut d = display::<Rgb565>();
    d.clear(Rgb565::BLACK).unwrap();
    d.flush().unwrap();
    d.framebuffer_mut()[4 * 16] = 0xFF;
    d.mark_dirty(4, 4);
    d.flush().unwrap();
    let mut want = vec![0; PIXELS * 2];
    want[4 * 16] = 0xFF;
    assert_eq!(d.scanout_mut().frames().0[..PIXELS * 2], want);
}

#[test]
fn a_failed_flush_is_tried_again() {
    let mut d = display::<Rgb565>();
    d.clear(Rgb565::GREEN).unwrap();
    d.scanout_mut().fail = true;
    assert_eq!(d.flush(), Err("swap"));
    assert!(!d.is_clean());
    d.scanout_mut().fail = false;
    d.flush().unwrap();
    let shown = decode::<Rgb565>(d.scanout_mut().frames().0);
    assert_eq!(shown, [Rgb565::GREEN; PIXELS]);
}

#[test]
fn build_rejects_bad_sizes_before_touching_the_panel() {
    let commands = Rc::default();
    let frame = PIXELS * 2;
    for (front, back, width) in [
        (frame - 1, frame, W),
        (frame, frame - 1, W),
        (frame, frame, 0),
    ] {
        let result = build::<Rgb565>(
            Host::new(front, back),
            DisplaySize::new(width, H),
            &commands,
        );
        assert!(matches!(result, Err(DriverError::InvalidConfiguration(_))));
    }
    assert_eq!(commands.get(), 0);

    let mut host = Host::new(frame, frame);
    host.fail = true;
    let result = build::<Rgb565>(host, DisplaySize::new(W, H), &commands);
    assert!(matches!(result, Err(DriverError::ScanoutError("start"))));
}
