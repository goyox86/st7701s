# st7701s

A `no_std` driver for the Sitronix ST7701S display controller (up to 480x864,
16.7M colors) on its RGB interface, as on the Makerfabs MaTouch ESP32-S3 2.1"
(480x480).

The ST7701S has no display RAM. The driver sets it up over a 3-wire serial link,
and your RGB peripheral must keep sending it frames.

## Features

- `ThreeWireSpi`, the 9-bit serial link on any three output pins, or your own
  `ControllerInterface`.
- Any reset line, through `ResetInterface`, or `NoReset` if it is not connected.
- Any RGB peripheral, through `ScanoutInterface`.
- `embedded-graphics` `DrawTarget`, with an `Rgb565` or `Rgb888` framebuffer.
- Presents only the rectangle that changed.
- Framebuffer read-back through `ReadbackTarget`.
- Command constants, in `commands`.

It needs `alloc`. Without the default `embedded-graphics` feature, only the setup
and control commands are left.

## Usage

```rust,ignore
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, PrimitiveStyle};
use st7701s::{
    ColorMode, DisplaySize, Framebuffer, NoReset, St7701, ThreeWireSpi, framebuffer_size,
};

const SIZE: DisplaySize = DisplaySize::new(480, 480);
const FB_SIZE: usize = framebuffer_size::<Rgb565>(SIZE);

// 4 us half periods, for an open-drain SDA with a 10k pull-up
let spi = ThreeWireSpi::new(cs, scl, sda, spi_delay, 4_000).unwrap();

let mut display = St7701::builder(spi, NoReset, SIZE)
    .with_init_commands(PANEL_INIT)
    .buffered::<Rgb565, _>(Framebuffer::heap::<FB_SIZE>(), rgb_panel)
    .build(ColorMode::Rgb666, &mut delay)
    .unwrap();

Circle::new(Point::new(100, 100), 50)
    .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
    .draw(&mut display)
    .unwrap();

display.flush().unwrap();
```

`ColorMode` is how the panel's data lines are wired, not the framebuffer's
format. It is only sent by the default init sequence.

### Init commands

Pass the panel vendor's settings. They replace the default sequence:

```rust,ignore
use st7701s::commands::{CND2BKXSEL, COLMOD, COMMAND1, DISPON, SLPOUT, SWRESET, bank, bk0};

static PANEL_INIT: &[st7701s::InitCommand] = &[
    (SWRESET, &[], 120), // needed with `NoReset`
    (CND2BKXSEL, &bank(0), 0),
    (bk0::LNESET, &[0x3B, 0x00], 0), // 480 lines
    // ... the rest of the vendor's settings ...
    (CND2BKXSEL, &COMMAND1, 0),
    (COLMOD, &[0x60], 0), // 18 data lines
    (SLPOUT, &[], 120),
    (DISPON, &[], 0),
];
```

### Implementing `ScanoutInterface`

```rust,ignore
impl ScanoutInterface for MyRgbPeripheral {
    type Error = core::convert::Infallible;

    /// Start sending frames.
    fn start(&mut self) -> Result<(), Self::Error> {
        self.enable();
        Ok(())
    }

    /// Copy the changed area into the memory the frames are sent from.
    fn present(&mut self, frame: &[u8], stride: usize, area: Area) -> Result<(), Self::Error> {
        let x = area.x as usize * 2; // 2 bytes per `Rgb565` pixel
        for y in area.y as usize..(area.y + area.height) as usize {
            let row = y * stride + x..y * stride + x + area.width as usize * 2;
            self.scanned_out[row.clone()].copy_from_slice(&frame[row]);
        }
        Ok(())
    }
}
```

Pixels are little-endian, with blue in the lowest bits. Copying into the frame
being sent can tear; keep two frames to avoid it.

## Datasheet

ST7701S V1.1, Sitronix, 2017/04.

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
