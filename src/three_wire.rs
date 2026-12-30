//! The 3-line serial interface, bit-banged.

use embedded_hal::delay::DelayNs;
use embedded_hal::digital::OutputPin;

use crate::ControllerInterface;

/// The controller's 3-wire serial interface on any three output pins.
///
/// Each byte goes out as nine bits, first a data/command bit and then the byte
/// from its most significant bit (datasheet section 8.2.1, p.58). Few SPI
/// peripherals send nine-bit words, and boards tend to reuse these pins, so
/// this drives them by hand. It only runs at init and for the odd command.
///
/// The controller samples SDA on SCL's rising edge. Between commands CS and SDA
/// are high and SCL is low, so SDA can be an open-drain pin shared with a
/// button.
pub struct ThreeWireSpi<CS, SCL, SDA, DELAY> {
    cs: CS,
    scl: SCL,
    sda: SDA,
    delay: DELAY,
    half_period_ns: u32,
}

impl<CS, SCL, SDA, DELAY> ThreeWireSpi<CS, SCL, SDA, DELAY>
where
    CS: OutputPin,
    SCL: OutputPin<Error = CS::Error>,
    SDA: OutputPin<Error = CS::Error>,
    DELAY: DelayNs,
{
    /// Take the pins and put them in their idle state.
    ///
    /// `half_period_ns` is both the time SDA has to settle before SCL rises
    /// and the time SCL stays high. The controller needs 33 ns; an open-drain
    /// SDA needs its pull-up's rise time, a few microseconds.
    pub fn new(
        cs: CS,
        scl: SCL,
        sda: SDA,
        delay: DELAY,
        half_period_ns: u32,
    ) -> Result<Self, CS::Error> {
        let mut this = Self {
            cs,
            scl,
            sda,
            delay,
            half_period_ns,
        };
        this.cs.set_high()?;
        this.scl.set_low()?;
        this.sda.set_high()?;
        Ok(this)
    }

    /// Give the pins back.
    pub fn release(self) -> (CS, SCL, SDA) {
        (self.cs, self.scl, self.sda)
    }

    fn write(&mut self, is_data: bool, byte: u8) -> Result<(), CS::Error> {
        let word = (is_data as u16) << 8 | byte as u16;
        for bit in (0..9).rev() {
            self.sda.set_state((word >> bit & 1 != 0).into())?;
            self.delay.delay_ns(self.half_period_ns);
            self.scl.set_high()?;
            self.delay.delay_ns(self.half_period_ns);
            self.scl.set_low()?;
        }
        Ok(())
    }
}

impl<CS, SCL, SDA, DELAY> ControllerInterface for ThreeWireSpi<CS, SCL, SDA, DELAY>
where
    CS: OutputPin,
    SCL: OutputPin<Error = CS::Error>,
    SDA: OutputPin<Error = CS::Error>,
    DELAY: DelayNs,
{
    type Error = CS::Error;

    fn send_command(&mut self, cmd: u8) -> Result<(), Self::Error> {
        self.send_command_with_data(cmd, &[])
    }

    fn send_command_with_data(&mut self, cmd: u8, data: &[u8]) -> Result<(), Self::Error> {
        self.cs.set_low()?;
        self.write(false, cmd)?;
        for &byte in data {
            self.write(true, byte)?;
        }
        self.cs.set_high()?;
        self.sda.set_high()?;
        self.delay.delay_ns(self.half_period_ns);
        Ok(())
    }
}
