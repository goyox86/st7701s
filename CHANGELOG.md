# Changelog

All notable changes to the `st7701s` crate are documented here. The
format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

While the crate is pre-`1.0`, breaking changes bump the **minor**
version (`0.y`), per SemVer's `0.x` rule.

## [0.1.0] - 2026-12-30

Initial release, for ST7701S panels on the RGB interface.

### Added

- **Core driver** — `ControllerInterface` and `ResetInterface` traits,
  builder pattern, sleep, MADCTL, inversion. `NoReset` is for boards
  without a reset line.
- **`ThreeWireSpi`** — the controller's 9-bit serial interface on any
  three output pins.
- **Command set** from the datasheet (V1.1, Sitronix, 2017/04), with the
  two banks of Command Table 2 in `commands::bk0` and `commands::bk1`.
- **`embedded-graphics` feature** (on by default), with:
  - `Unbuffered`, a `DrawTarget` without a framebuffer in the driver:
    each draw goes straight to the host.
  - `Buffered`, a framebuffer that is a `DrawTarget` and a
    `ReadbackTarget` and tracks the rectangle that changed.
  - `DoubleBuffered`, the same without a framebuffer in the driver: it
    draws in the one of the host's two frames that is not on show.
  - `ScanoutInterface`, through which the first two write to the host's
    RGB peripheral, and `SwapInterface` for the third.
  - `St7701sColor`, a color trait with impls for `Rgb565` and `Rgb888`.
