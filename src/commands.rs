//! ST7701S command set.
//!
//! Reference: ST7701S Datasheet V1.1, Sitronix Technology Corporation, 2017/04.
//!
//! Command Table 1 (section 12.2) is always available. Command Table 2
//! (section 12.3) is split into banks that reuse the same codes for different
//! registers, so select one first with [`CND2BKXSEL`] and [`bank`]. They live
//! in [`bk0`] and [`bk1`].
//!
//! Panel tables from vendors also write registers the datasheet does not
//! describe, such as the gate timing at 0xE0 to 0xED in bank 1.

/// No Operation (p.187)
pub const NOP: u8 = 0x00;

/// Software Reset — wait 5 ms, or 120 ms before Sleep Out if sent in sleep mode
/// (p.188)
pub const SWRESET: u8 = 0x01;

/// Read Display ID (p.189)
pub const RDDID: u8 = 0x04;

/// Read Number of Errors on DSI (p.190)
pub const RDNUMED: u8 = 0x05;

/// Read the first pixel of Red Color (p.191)
pub const RDRED: u8 = 0x06;

/// Read the first pixel of Green Color (p.192)
pub const RDGREEN: u8 = 0x07;

/// Read the first pixel of Blue Color (p.193)
pub const RDBLUE: u8 = 0x08;

/// Read Display Power Mode (p.194)
pub const RDDPM: u8 = 0x0A;

/// Read Display MADCTL (p.195)
pub const RDDMADCTL: u8 = 0x0B;

/// Read Display Pixel Format (p.196)
pub const RDDCOLMOD: u8 = 0x0C;

/// Read Display Image Mode (p.197)
pub const RDDIM: u8 = 0x0D;

/// Read Display Signal Mode (p.198)
pub const RDDSM: u8 = 0x0E;

/// Read Display Self-Diagnostic Result (p.199)
pub const RDDSDR: u8 = 0x0F;

/// Sleep In — takes about 120 ms (p.200)
pub const SLPIN: u8 = 0x10;

/// Sleep Out (p.201)
pub const SLPOUT: u8 = 0x11;

/// Partial Display Mode On (p.202)
pub const PTLON: u8 = 0x12;

/// Normal Display Mode On (p.203)
pub const NORON: u8 = 0x13;

/// Display Inversion Off (p.204)
pub const INVOFF: u8 = 0x20;

/// Display Inversion On (p.205)
pub const INVON: u8 = 0x21;

/// All Pixel Off (p.206)
pub const ALLPOFF: u8 = 0x22;

/// All Pixel ON (p.207)
pub const ALLPON: u8 = 0x23;

/// Gamma Set (p.208)
pub const GAMSET: u8 = 0x26;

/// Display Off (p.209)
pub const DISPOFF: u8 = 0x28;

/// Display On (p.210)
pub const DISPON: u8 = 0x29;

/// Tearing Effect Line OFF (p.211)
pub const TEOFF: u8 = 0x34;

/// Tearing Effect Line ON (p.212)
pub const TEON: u8 = 0x35;

/// Display Data Access Control (p.214)
pub const MADCTL: u8 = 0x36;

/// Idle Mode Off (p.215)
pub const IDMOFF: u8 = 0x38;

/// Idle Mode On (p.216)
pub const IDMON: u8 = 0x39;

/// Interface Pixel Format (p.218)
pub const COLMOD: u8 = 0x3A;

/// Get Scan Line (p.219)
pub const GSL: u8 = 0x45;

/// Write Display Brightness (p.220)
pub const WRDISBV: u8 = 0x51;

/// Read Display Brightness Value (p.221)
pub const RDDISBV: u8 = 0x52;

/// Write CTRL Display (p.222)
pub const WRCTRLD: u8 = 0x53;

/// Read CTRL Value Display (p.224)
pub const RDCTRLD: u8 = 0x54;

/// Write Content Adaptive Brightness Control and Color Enhancement (p.225)
pub const WRCACE: u8 = 0x55;

/// Read Content Adaptive Brightness Control (p.227)
pub const RDCABC: u8 = 0x56;

/// Write CABC Minimum Brightness (p.229)
pub const WRCABCMB: u8 = 0x5E;

/// Read CABC Minimum Brightness (p.230)
pub const RDCABCMB: u8 = 0x5F;

/// Read Automatic Brightness Control Self-Diagnostic Result (p.231)
pub const RDABCSDR: u8 = 0x68;

/// Read Black/White Low Bits (p.232)
pub const RDBWLB: u8 = 0x70;

/// Read Bkx (p.233)
pub const RDBKX: u8 = 0x71;

/// Read Bky (p.234)
pub const RDBKY: u8 = 0x72;

/// Read Wx (p.235)
pub const RDWX: u8 = 0x73;

/// Read Wy (p.236)
pub const RDWY: u8 = 0x74;

/// Read Red/Green Low Bits (p.237)
pub const RDRGLB: u8 = 0x75;

/// Read Rx (p.238)
pub const RDRX: u8 = 0x76;

/// Read Ry (p.239)
pub const RDRY: u8 = 0x77;

/// Read Gx (p.240)
pub const RDGX: u8 = 0x78;

/// Read Gy (p.241)
pub const RDGY: u8 = 0x79;

/// Read Blue/A Color Low Bits (p.242)
pub const RDBALB: u8 = 0x7A;

/// Read Bx (p.243)
pub const RDBX: u8 = 0x7B;

/// Read By (p.244)
pub const RDBY: u8 = 0x7C;

/// Read Ax (p.245)
pub const RDAX: u8 = 0x7D;

/// Read Ay (p.246)
pub const RDAY: u8 = 0x7E;

/// Read DDB Start (p.247)
pub const RDDDBS: u8 = 0xA1;

/// Read DDB Continue (p.249)
pub const RDDDBC: u8 = 0xA8;

/// Read First Checksum (p.250)
pub const RDFCS: u8 = 0xAA;

/// Read Continue Checksum (p.251)
pub const RDCCS: u8 = 0xAF;

/// Read ID1 (p.252)
pub const RDID1: u8 = 0xDA;

/// Read ID2 (p.253)
pub const RDID2: u8 = 0xDB;

/// Read ID3 (p.254)
pub const RDID3: u8 = 0xDC;

/// Command2 Bank Selection (p.260) — takes [`bank`]'s parameters
pub const CND2BKXSEL: u8 = 0xFF;

/// [`CND2BKXSEL`] parameters that return to Command Table 1.
pub const COMMAND1: [u8; 5] = [0x77, 0x01, 0x00, 0x00, 0x00];

/// [`CND2BKXSEL`] parameters that select bank `n` (0, 1 or 3) of Command
/// Table 2.
pub const fn bank(n: u8) -> [u8; 5] {
    [0x77, 0x01, 0x00, 0x00, 0x10 | (n & 0x0F)]
}

/// [`MADCTL`] bit: scan the lines in reverse.
pub const MADCTL_ML: u8 = 0x10;

/// [`MADCTL`] bit: the panel's subpixels are in BGR order.
pub const MADCTL_BGR: u8 = 0x08;

/// Command Table 2, bank 0: gamma, line and porch settings, picture quality.
pub mod bk0 {
    /// Positive Voltage Gamma Control (p.261)
    pub const PVGAMCTRL: u8 = 0xB0;

    /// Negative Voltage Gamma Control (p.263)
    pub const NVGAMCTRL: u8 = 0xB1;

    /// Digital Gamma Enable (p.265)
    pub const DGMEN: u8 = 0xB8;

    /// Digital Gamma Look-up Table for Red (p.266)
    pub const DGMLUTR: u8 = 0xB9;

    /// Digital Gamma Look-up Table for Blue (p.267)
    pub const DGMLUTB: u8 = 0xBA;

    /// PWM CLK select (p.268)
    pub const PWMCLKSEL: u8 = 0xBC;

    /// Display Line Setting (p.269)
    pub const LNESET: u8 = 0xC0;

    /// Porch Control (p.270)
    pub const PORCTRL: u8 = 0xC1;

    /// Inversion Selection and Frame Rate Control (p.271)
    pub const INVSET: u8 = 0xC2;

    /// RGB control (p.272)
    pub const RGBCTRL: u8 = 0xC3;

    /// Partial Mode Control (p.273)
    pub const PARCTRL: u8 = 0xC5;

    /// X-direction Control (p.274)
    pub const SDIR: u8 = 0xC7;

    /// Pseudo-Dot Inversion Driving (p.275)
    pub const PDOSET: u8 = 0xC8;

    /// Color Control (p.276)
    pub const COLCTRL: u8 = 0xCD;

    /// Spread Spectrum Control (p.277)
    pub const SSCTRL: u8 = 0xCE;

    /// Sunlight Readable Enhancement (p.278)
    pub const SECTRL: u8 = 0xE0;

    /// Noise Reduce Control (p.279)
    pub const NRCTRL: u8 = 0xE1;

    /// Sharpness Control (p.280)
    pub const SHPCTRL: u8 = 0xE2;

    /// Color Calibration Control (p.281)
    pub const CCCTRL: u8 = 0xE3;

    /// Skin Tone Preservation Control (p.282)
    pub const SKCTRL: u8 = 0xE4;

    /// NVM Address Setting Enable (p.283)
    pub const NVMSETE: u8 = 0xEA;

    /// CABC Control (p.284)
    pub const CABCCTRL: u8 = 0xEE;
}

/// Command Table 2, bank 1: voltages, power and MIPI settings.
pub mod bk1 {
    /// Vop Amplitude (p.287)
    pub const VRHS: u8 = 0xB0;

    /// VCOM amplitude setting (p.288)
    pub const VCOMS: u8 = 0xB1;

    /// VGH Voltage setting (p.289)
    pub const VGHSS: u8 = 0xB2;

    /// TEST Command Setting (p.290)
    pub const TESTCMD: u8 = 0xB3;

    /// VGL Voltage setting (p.291)
    pub const VGLS: u8 = 0xB5;

    /// Power Control 1 (p.292)
    pub const PWCTRL1: u8 = 0xB7;

    /// Power Control 2 (p.293)
    pub const PWCTRL2: u8 = 0xB8;

    /// Power Control 3 (p.294)
    pub const PWCTRL3: u8 = 0xB9;

    /// Power pumping clk selection 1 (p.295)
    pub const PCLKS1: u8 = 0xBA;

    /// Power pumping clk selection 2 (p.296)
    pub const PCLKS2: u8 = 0xBB;

    /// Power pumping clk selection 3 (p.297)
    pub const PCLKS3: u8 = 0xBC;

    /// Source Pre-Drive Timing 1 (p.298)
    pub const SPD1: u8 = 0xC1;

    /// Source EQ2 Setting (p.299)
    pub const SPD2: u8 = 0xC2;

    /// MIPI Setting 1 (p.300)
    pub const MIPISET1: u8 = 0xD0;

    /// MIPI Setting 2 (p.301)
    pub const MIPISET2: u8 = 0xD1;

    /// MIPI Setting 3 (p.303)
    pub const MIPISET3: u8 = 0xD2;

    /// MIPI Setting 4 (p.304)
    pub const MIPISET4: u8 = 0xD3;
}
