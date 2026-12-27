//! The displays: Pmod OLED and Grove OLED.

use std::path::Path;

use super::{invalid, GroveGroup, Pmod};
use crate::{drivers::microblaze::MicroblazeInfo, Overlay, Result};

const CLEAR: u32 = 0x1;
const PRINT_STRING: u32 = 0x3;
const DRAW_LINE: u32 = 0x5;
const DRAW_RECT: u32 = 0x7;

const CONFIG_IOP_SWITCH: u32 = 0x1;
const SET_NORMAL_DISPLAY: u32 = 0x3;
const SET_INVERSE_DISPLAY: u32 = 0x5;
const SET_PAGE_MODE: u32 = 0x9;
const SET_HORIZONTAL_MODE: u32 = 0xB;
const SET_TEXT_XY: u32 = 0xD;
const CLEAR_DISPLAY: u32 = 0xF;
const SET_CONTRAST_LEVEL: u32 = 0x11;
const PUT_STRING: u32 = 0x13;

/// The Pmod OLED, a monochrome display of 128 by 32 pixels: PYNQ's `Pmod_OLED`.
#[derive(Debug)]
pub struct Oled {
    /// The IO processor.
    pub microblaze: Pmod,
}

impl Oled {
    /// The program this driver needs.
    pub const PROGRAM: &'static str = "pmod_oled.bin";

    /// Starts the program at `program` on the IO processor and clears the display.
    pub fn new(overlay: &Overlay, info: &MicroblazeInfo, program: impl AsRef<Path>) -> Result<Self> {
        let oled = Self { microblaze: Pmod::new(overlay, info, program)? };
        oled.clear()?;
        Ok(oled)
    }

    /// Clears the display.
    pub fn clear(&self) -> Result<()> {
        self.microblaze.write_blocking_command(CLEAR)
    }

    /// Writes up to 63 characters at position `x`, `y`.
    pub fn write(&self, text: &str, x: u8, y: u8) -> Result<()> {
        let length = text.chars().count();
        if length >= 64 {
            return Err(invalid("Text too long to be displayed."));
        }
        let mut data = vec![length as u32, x.into(), y.into()];
        data.extend(text.chars().map(u32::from));
        self.microblaze.write_mailbox(0, &data)?;
        self.microblaze.write_blocking_command(PRINT_STRING)
    }

    fn draw(&self, coordinates: [u8; 4], command: u32) -> Result<()> {
        self.microblaze.write_mailbox(0, &coordinates.map(u32::from))?;
        self.microblaze.write_blocking_command(command)
    }

    /// Draws a straight line from (`x1`, `y1`) to (`x2`, `y2`).
    pub fn draw_line(&self, x1: u8, y1: u8, x2: u8, y2: u8) -> Result<()> {
        self.draw([x1, y1, x2, y2], DRAW_LINE)
    }

    /// Draws a rectangle with corners (`x1`, `y1`) and (`x2`, `y2`).
    pub fn draw_rect(&self, x1: u8, y1: u8, x2: u8, y2: u8) -> Result<()> {
        self.draw([x1, y1, x2, y2], DRAW_RECT)
    }
}

/// The Grove OLED, a monochrome display of 128 by 64 pixels: PYNQ's `Grove_OLED`.
#[derive(Debug)]
pub struct GroveOled {
    /// The IO processor.
    pub microblaze: Pmod,
}

impl GroveOled {
    /// The program this driver needs.
    pub const PROGRAM: &'static str = "pmod_grove_oled.bin";

    /// Starts the program for the display on group G3 or G4, and clears it.
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        group: GroveGroup,
    ) -> Result<Self> {
        let group = group.require_i2c()?;
        let oled = Self { microblaze: Pmod::new(overlay, info, program)? };
        oled.microblaze.write_mailbox(0, &group.pins())?;
        oled.microblaze.write_blocking_command(CONFIG_IOP_SWITCH)?;
        oled.set_horizontal_mode()?;
        oled.clear()?;
        Ok(oled)
    }

    /// Writes text at the current position. Clear the display first to show only this text.
    pub fn write(&self, text: &str) -> Result<()> {
        let mut data = vec![text.chars().count() as u32];
        data.extend(text.chars().map(u32::from));
        self.microblaze.write_mailbox(0, &data)?;
        self.microblaze.write_blocking_command(PUT_STRING)
    }

    /// Clears the display.
    pub fn clear(&self) -> Result<()> {
        self.microblaze.write_blocking_command(CLEAR_DISPLAY)
    }

    /// Sets where the next text starts.
    pub fn set_position(&self, row: u32, column: u32) -> Result<()> {
        self.microblaze.write_mailbox(0, &[row, column])?;
        self.microblaze.write_blocking_command(SET_TEXT_XY)
    }

    /// Shows lit pixels on a dark background.
    pub fn set_normal_mode(&self) -> Result<()> {
        self.microblaze.write_blocking_command(SET_NORMAL_DISPLAY)
    }

    /// Shows dark pixels on a lit background.
    pub fn set_inverse_mode(&self) -> Result<()> {
        self.microblaze.write_blocking_command(SET_INVERSE_DISPLAY)
    }

    /// Selects the paged addressing mode.
    pub fn set_page_mode(&self) -> Result<()> {
        self.microblaze.write_blocking_command(SET_PAGE_MODE)
    }

    /// Selects the horizontal addressing mode.
    pub fn set_horizontal_mode(&self) -> Result<()> {
        self.microblaze.write_blocking_command(SET_HORIZONTAL_MODE)
    }

    /// Sets the contrast.
    pub fn set_contrast(&self, brightness: u8) -> Result<()> {
        self.microblaze.write_mailbox(0, &[brightness.into()])?;
        self.microblaze.write_blocking_command(SET_CONTRAST_LEVEL)
    }
}
