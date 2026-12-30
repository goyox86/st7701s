//! What a controller sees on the three wires.

use std::cell::RefCell;
use std::convert::Infallible;
use std::rc::Rc;

use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{ErrorType, OutputPin};
use st7701s::{ControllerInterface, ThreeWireSpi};

/// A controller that samples SDA on SCL's rising edge while CS is low.
#[derive(Default)]
struct Bus {
    cs: bool,
    scl: bool,
    sda: bool,
    now_ns: u64,
    sda_changed: u64,
    scl_rose: u64,
    min_setup: Option<u64>,
    min_high: Option<u64>,
    bits: Vec<bool>,
    /// The bits of each CS-low period.
    frames: Vec<Vec<bool>>,
}

#[derive(Clone, Copy)]
enum Line {
    Cs,
    Scl,
    Sda,
}

struct Pin(Rc<RefCell<Bus>>, Line);

impl ErrorType for Pin {
    type Error = Infallible;
}

impl Pin {
    fn set(&self, high: bool) {
        let bus = &mut *self.0.borrow_mut();
        let now = bus.now_ns;
        match self.1 {
            Line::Cs => {
                if high && !bus.cs {
                    bus.frames.push(std::mem::take(&mut bus.bits));
                }
                bus.cs = high;
            }
            Line::Scl => {
                if high && !bus.scl && !bus.cs {
                    bus.bits.push(bus.sda);
                    let setup = now - bus.sda_changed;
                    bus.min_setup = Some(bus.min_setup.map_or(setup, |m| m.min(setup)));
                    bus.scl_rose = now;
                }
                if !high && bus.scl {
                    let width = now - bus.scl_rose;
                    bus.min_high = Some(bus.min_high.map_or(width, |m| m.min(width)));
                }
                bus.scl = high;
            }
            Line::Sda => {
                assert!(!bus.scl, "SDA moved while SCL was high");
                if bus.sda != high {
                    bus.sda_changed = now;
                }
                bus.sda = high;
            }
        }
    }
}

impl OutputPin for Pin {
    fn set_low(&mut self) -> Result<(), Infallible> {
        self.set(false);
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), Infallible> {
        self.set(true);
        Ok(())
    }
}

struct Clock(Rc<RefCell<Bus>>);

impl DelayNs for Clock {
    fn delay_ns(&mut self, ns: u32) {
        self.0.borrow_mut().now_ns += ns as u64;
    }
}

fn spi(bus: &Rc<RefCell<Bus>>) -> ThreeWireSpi<Pin, Pin, Pin, Clock> {
    let pin = |line| Pin(bus.clone(), line);
    ThreeWireSpi::new(
        pin(Line::Cs),
        pin(Line::Scl),
        pin(Line::Sda),
        Clock(bus.clone()),
        100,
    )
    .unwrap()
}

/// Nine bits: data/command, then the byte from its top bit.
fn word(is_data: bool, byte: u8) -> Vec<bool> {
    let mut bits = vec![is_data];
    bits.extend((0..8).rev().map(|i| byte >> i & 1 != 0));
    bits
}

#[test]
fn a_command_is_nine_bits_with_the_dc_bit_low() {
    let bus = Rc::default();
    let mut spi = spi(&bus);
    bus.borrow_mut().frames.clear();
    spi.send_command(0x11).unwrap();
    assert_eq!(bus.borrow().frames, [word(false, 0x11)]);
}

#[test]
fn parameters_follow_in_the_same_frame_with_the_dc_bit_high() {
    let bus = Rc::default();
    let mut spi = spi(&bus);
    bus.borrow_mut().frames.clear();
    spi.send_command_with_data(0xFF, &[0x77, 0x01, 0x80])
        .unwrap();
    let want = [
        word(false, 0xFF),
        word(true, 0x77),
        word(true, 0x01),
        word(true, 0x80),
    ]
    .concat();
    assert_eq!(bus.borrow().frames, [want]);
}

#[test]
fn the_lines_idle_with_only_the_clock_low() {
    let bus = Rc::default();
    let mut spi = spi(&bus);
    let idle = |bus: &Rc<RefCell<Bus>>| {
        let bus = bus.borrow();
        assert!(bus.cs && bus.sda && !bus.scl);
    };
    idle(&bus);
    // A last bit of 0, which leaves SDA low.
    spi.send_command(0x10).unwrap();
    idle(&bus);
}

#[test]
fn sda_settles_and_scl_stays_high_for_the_half_period() {
    let bus = Rc::default();
    let mut spi = spi(&bus);
    spi.send_command_with_data(0xA5, &[0x5A, 0xFF, 0x00])
        .unwrap();
    assert!(bus.borrow().min_setup.unwrap() >= 100);
    assert!(bus.borrow().min_high.unwrap() >= 100);
}
