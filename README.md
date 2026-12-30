# st7701

A `no_std` Rust driver for the **Sitronix ST7701S** TFT-LCD display controller
(up to 480x864, 16.7M color), on its RGB interface.

The ST7701S has no display RAM. It is set up over a 3-wire serial link and then
shows whatever the host sends over a parallel RGB interface, which has to go on
for as long as the picture should. It is found in small, often round, panels
such as the one of the **Makerfabs MaTouch ESP32-S3 2.1"** (480x480).

## Features

- `ThreeWireSpi` — the 9-bit serial interface on any three output pins, or
  implement `ControllerInterface` yourself.
- Generic over the reset pin with `ResetInterface`, and `NoReset` for boards
  that do not connect it.
- Generic over the host's RGB peripheral with `ScanoutInterface`.
- **Buffered mode** (requires the `embedded-graphics` feature) — an internal
  framebuffer with `DrawTarget` and `ReadbackTarget` support. Only the changed
  rectangle is presented.
- Builder pattern with `with_init_commands()` for the panel's own settings.
- Static or heap-allocated framebuffer, in RGB565 or RGB888.
- The command set from the datasheet (V1.1, Sitronix, 2017/04), including both
  banks of Command Table 2.

## Cargo features

| Feature              | Default | Description                                         |
| -------------------- | ------- | --------------------------------------------------- |
| `embedded-graphics`  | **yes** | `DrawTarget` support, buffered mode, color trait    |

Without the feature the crate provides the core driver (commands, sleep, MADCTL,
inversion) with zero dependency on `embedded-graphics-core`.

## Usage

```rust,ignore
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, PrimitiveStyle};
use st7701::{
    ColorMode, DisplaySize, Framebuffer, NoReset, St7701, ThreeWireSpi, framebuffer_size,
};

const SIZE: DisplaySize = DisplaySize::new(480, 480);
const FB_SIZE: usize = framebuffer_size::<Rgb565>(SIZE);

// 4 us half periods, for an open-drain SDA with a 10k pull-up
let spi = ThreeWireSpi::new(cs, scl, sda, delay, 4_000)?;

let mut display = St7701::builder(spi, NoReset, SIZE)
    .with_init_commands(PANEL_INIT)
    .buffered::<Rgb565, _>(Framebuffer::heap::<FB_SIZE>(), rgb_panel)
    .build(ColorMode::Rgb666, &mut delay)?;

Circle::new(Point::new(100, 100), 50)
    .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
    .draw(&mut display)?;

display.flush()?; // presents only the changed rectangle
```

`ColorMode` is how the panel's data lines are wired, not the framebuffer's
format. A board can leave out the lowest lines of an 18-bit panel, as the one
above does, and draw in RGB565.

### Init commands

Gamma, voltages and gate timing belong to the glass, not to the controller.
Unless the module's are stored in the controller, pass the vendor's table:

```rust,ignore
use st7701::commands::{CND2BKXSEL, COMMAND1, DISPON, SLPOUT, SWRESET, bank, bk0};

static PANEL_INIT: &[st7701::InitCommand] = &[
    (SWRESET, &[], 120),
    (CND2BKXSEL, &bank(0), 0),
    (bk0::LNESET, &[0x3B, 0x00], 0), // 480 lines
    // ... the rest of the vendor's settings ...
    (CND2BKXSEL, &COMMAND1, 0),
    (SLPOUT, &[], 120),
    (DISPON, &[], 0),
];
```

### Implementing `ScanoutInterface`

`start()` starts sending frames, and `present()` copies the changed area of the
driver's framebuffer into the memory they are sent from:

```rust,ignore
impl ScanoutInterface for MyRgbPeripheral {
    type Error = core::convert::Infallible;

    fn start(&mut self) -> Result<(), Self::Error> {
        self.enable();
        Ok(())
    }

    fn present(&mut self, frame: &[u8], stride: usize, area: Area) -> Result<(), Self::Error> {
        let x = area.x as usize * 2;
        for y in area.y as usize..(area.y + area.height) as usize {
            let row = y * stride + x..y * stride + x + area.width as usize * 2;
            self.scanned_out[row.clone()].copy_from_slice(&frame[row]);
        }
        Ok(())
    }
}
```

This one can tear, as it may write a row while it is being sent. To avoid that,
keep two frames and show the one not being written, remembering that it also
lacks the area presented before.

Pixels are little-endian, with blue in the lowest bits.

## Datasheet

ST7701S Datasheet V1.1, Sitronix Technology Corporation, 2017/04 (308 pages).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
  http://www.apache.org/licenses/LICENSE-2.0)
- MIT License ([LICENSE-MIT](LICENSE-MIT) or
  http://opensource.org/licenses/MIT)

at your option.
