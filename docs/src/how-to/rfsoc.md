# Use the RF data converters

On RFSoC boards, program the clock chips and then control the converters. This has not been run on a board
yet.

## Program the clock chips

[`rfclk`](../api/urynq/rfclk/index.html) is PYNQ's `xrfclk`. It needs root and no cargo feature. The
register values come from files exported by TI's TICS Pro, named `<CHIP>_<MHz>.txt`, such as
`LMK04828_245.76.txt` and `LMX2594_491.52.txt`. Board support packages install them.

```rust,ignore
use urynq::rfclk::Chips;

let chips = Chips::find()?;
chips.program_dir("/usr/share/tics", 245.76, 491.52)?; // LMK MHz, LMX MHz
```

[`Chips::find`](../api/urynq/rfclk/struct.Chips.html#method.find) finds the LMK and LMX chips in the
device tree and binds them to `spidev`. It fails unless there is at least one of each.
[`program_dir`](../api/urynq/rfclk/struct.Chips.html#method.program_dir) programs the LMK chips first,
because the LMX chips depend on them. Use the directory where your board keeps the files.

To give register values yourself, read them with
[`read_tics`](../api/urynq/rfclk/fn.read_tics.html) and pass them to
[`Chips::program`](../api/urynq/rfclk/struct.Chips.html#method.program).

## Enable the driver

The converter driver is the `rfdc` feature. It builds AMD's C driver with clang:

```bash
cargo add urynq --features rfdc
```

If `urynq` comes from a path or a git repository, add `features = ["rfdc"]` to its line in `Cargo.toml`.
Set the `URYNQ_CLANG` environment variable to use a compiler other than `clang`. See
[Cargo features and targets](../reference/features.md).

## Take the driver

```rust,ignore
use urynq::rfdc::Rfdc;

let rfdc: Rfdc = overlay.ip("usp_rf_data_converter_0")?;
let adc = rfdc.adc_tile(0).block(1); // tiles 0 to 3, blocks 0 to 3
let dac = rfdc.dac_tile(0);
```

[`Rfdc`](../api/urynq/rfdc/struct.Rfdc.html) is for `usp_rf_data_converter` 2.3, 2.4 and 2.6.

## Find the method for a PYNQ property

A property `X` of PYNQ's `xrfdc` is a method `x()`, and `set_x(value)` if it can be written. Other
functions keep their names in snake case. Each method names the C function it calls, and the C driver's
documentation ([PG269](https://docs.amd.com/r/en-US/pg269-rf-data-converter)) gives the meaning and units
of the values. Numeric constants of the C driver, such as `XRFDC_EVENT_MIXER`, are not exported; pass the
number.

A call that fails returns `Error::Rfdc`. The messages of the C driver go to the `log` crate.

## Read the PLL of a tile

```rust,ignore
let tile = rfdc.dac_tile(0);
let pll = tile.pll_config()?;
println!("enabled {} sample rate {}", pll.Enabled, pll.SampleRate);
println!("lock status {}", tile.pll_lock_status()?); // 2 is locked
```

To change the sample rate at run time, use
[`dynamic_pll_config`](../api/urynq/rfdc/struct.DacTile.html#method.dynamic_pll_config) with the clock
source (0 external, 1 internal PLL), the reference clock frequency and the sampling rate.

## Set the Nyquist zone

```rust,ignore
rfdc.adc_tile(0).block(1).set_nyquist_zone(2)?; // 1 is odd zones, 2 is even zones
```

## Change the mixer

Read the settings, change what you need, write them back, and send the update event that makes them take
effect:

```rust,ignore
let block = rfdc.dac_tile(0).block(0);
let mut mixer = block.mixer_settings()?;
mixer.Freq = 100.0; // NCO frequency in MHz
block.set_mixer_settings(&mut mixer)?;
block.update_event(1)?; // XRFDC_EVENT_MIXER
```

This applies to a fine mixer whose event source is the tile or the slice. With another event source, such
as SYSREF, trigger that source instead.

## Synchronize tiles

Multi-tile synchronization is done for the ADC tiles (type 0) or the DAC tiles (type 1):

```rust,ignore
let mut sync = Rfdc::multi_converter_init(0, None, None)?; // reference tile 0
sync.Tiles = 0b0101; // tiles 0 and 2
rfdc.multi_converter_sync(1, &mut sync)?;
println!("latency {:?}", sync.Latency);
```

The design and the clocks have to support it, with SYSREF. See the multi-tile synchronization chapter of
PG269.

## Freeze the ADC calibration

```rust,ignore
let block = rfdc.adc_tile(0).block(0);
let mut freeze = block.cal_freeze()?;
freeze.FreezeCalibration = 1;
block.set_cal_freeze(&mut freeze)?;
println!("frozen: {}", block.cal_freeze()?.CalFrozen);
```

The structures and all methods are listed in the
[`rfdc` API documentation](../api/urynq/rfdc/index.html).
