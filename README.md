# st7701s

A `no_std` driver for the Sitronix ST7701S display controller (up to 480x864,
16.7M colors) on its RGB interface.

The ST7701S has no display RAM. The driver sets it up over a 3-wire serial link,
and your RGB peripheral must keep sending it frames.

## Features

- `ThreeWireSpi`, the 9-bit serial link on any three output pins, or your own
  `ControllerInterface`.
- Any reset line, through `ResetInterface`, or `NoReset` if it is not connected.
- Any RGB peripheral, through `ScanoutInterface`.
- `embedded-graphics` `DrawTarget` in `Rgb565` or `Rgb888`: unbuffered, buffered
  or double-buffered.
- Sends only the rectangle that changed.
- Framebuffer read-back through `ReadbackTarget`.
- Constants for the datasheet's commands, in `commands`.

It needs `alloc`. Without the default `embedded-graphics` feature, only the setup
and control commands are left.

## Usage

```toml
[dependencies]
st7701s = "0.1"
```

```rust,ignore
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, PrimitiveStyle};
use st7701s::{ColorMode, DisplaySize, St7701s, ThreeWireSpi};

const SIZE: DisplaySize = DisplaySize::new(480, 864);

// 1 us half periods. The controller needs 33 ns; allow for slow-rising pins.
let spi = ThreeWireSpi::new(cs, scl, sda, spi_delay, 1_000).unwrap();

let mut display = St7701s::builder(spi, reset, SIZE)
    .with_init_commands(PANEL_INIT)
    .unbuffered::<Rgb565, _>(rgb_panel)
    .build(ColorMode::Rgb565, &mut delay)
    .unwrap();

Circle::new(Point::new(100, 100), 50)
    .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
    .draw(&mut display)
    .unwrap();
```

`ColorMode` is how the panel's data lines are wired, not the framebuffer's
format. It is only sent by the default init sequence.

### Drawing modes

| Builder call         | Frames in the driver | In your peripheral | To show a drawing                    |
| -------------------- | -------------------- | ------------------ | ------------------------------------ |
| `.unbuffered()`      | none                 | 1                  | nothing, each draw goes to the panel |
| `.buffered()`        | 1                    | 1 or 2             | `flush()`, writes what changed       |
| `.double_buffered()` | none                 | 2                  | `flush()`, swaps the two             |
| none                 | none                 | yours to manage    | not a `DrawTarget`                   |

- Unbuffered takes the least memory. A drawing in progress can be seen, and
  there is no `ReadbackTarget`.
- Buffered hides drawings in progress. To avoid tearing as well, give the
  peripheral two frames.
- Double-buffered does both with two frames in all. `flush()` waits until the
  peripheral has moved on to the new frame.

```rust,ignore
const FB_SIZE: usize = framebuffer_size::<Rgb565>(SIZE);

.buffered::<Rgb565, _>(Framebuffer::heap::<FB_SIZE>(), rgb_panel)
```

### Init commands

Pass the panel vendor's settings. They replace the default sequence:

```rust,ignore
use st7701s::commands::{CND2BKXSEL, COLMOD, COMMAND1, DISPON, SLPOUT, SWRESET, bank};

static PANEL_INIT: &[st7701s::InitCommand] = &[
    (SWRESET, &[], 120), // needed with `NoReset`
    (CND2BKXSEL, &bank(0), 0),
    // ... the panel's settings in bank 0, then in the other banks ...
    (CND2BKXSEL, &COMMAND1, 0),
    (COLMOD, &[0x50], 0), // 16 data lines
    (SLPOUT, &[], 120),
    (DISPON, &[], 0),
];
```

### Implementing `ScanoutInterface`

For the unbuffered and buffered modes:

```rust,ignore
impl ScanoutInterface for MyRgbPeripheral {
    type Error = core::convert::Infallible;

    /// Start sending frames.
    fn start(&mut self) -> Result<(), Self::Error> {
        self.enable();
        Ok(())
    }

    /// Store pixels in row `y`, from column `x`.
    fn write(&mut self, x: u16, y: u16, pixels: &[u8]) -> Result<(), Self::Error> {
        let start = (y as usize * WIDTH + x as usize) * 2; // 2 bytes per `Rgb565` pixel
        self.frame[start..start + pixels.len()].copy_from_slice(pixels);
        Ok(())
    }
}
```

Pixels are little-endian, with blue in the lowest bits. `end_frame()`, called
after each `flush()`, is optional.

### Implementing `SwapInterface`

For the double-buffered mode:

```rust,ignore
impl SwapInterface for MyRgbPeripheral {
    type Error = core::convert::Infallible;

    fn start(&mut self) -> Result<(), Self::Error> {
        self.enable();
        Ok(())
    }

    /// The frame on show, and the other one.
    fn frames(&self) -> (&[u8], &[u8]) {
        (&*self.front, &*self.back)
    }

    fn frames_mut(&mut self) -> (&[u8], &mut [u8]) {
        (&*self.front, &mut *self.back)
    }

    /// Show the other one, and wait until the first is no longer read.
    fn swap(&mut self) -> Result<(), Self::Error> {
        self.show_from_next_refresh(self.back.as_ptr());
        self.wait_for_refresh();
        core::mem::swap(&mut self.front, &mut self.back);
        Ok(())
    }
}
```

## Datasheet

ST7701S V1.1, Sitronix, 2017/04.

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
