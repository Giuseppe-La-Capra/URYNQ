# Reconfigure part of the logic

Load a partial bitstream into a region of a running design with
[`Overlay::pr_download`](../api/urynq/overlay/struct.Overlay.html#method.pr_download), as PYNQ's
`pr_download`. This has not been run on a board yet.

## Prepare the files

| File | Needed | What it is |
|---|---|---|
| `partial.bit` | yes | the partial bitstream, made for this region of the loaded design |
| `partial.hwh` | yes | the handoff file of the region's design, next to the bitstream, with the same name |
| `partial.dtbo` | no | a device tree overlay for the region; you pass its path |

The name of the region is the path of the hierarchy in the full design, such as `pr_0`.

A `.dtbo` next to the partial bitstream is not picked up by itself.

## Stop using the region

Before you load:

- Drop the drivers of IP in the region. An IP that is still held counts as in use, also through the
  new overlay.
- Stop traffic into and out of the region. `pr_download` does not use decouplers or shutdown managers;
  if your design has one, control it yourself.

## Load the partial bitstream

```rust,ignore
use std::path::Path;

// SAFETY: partial.hwh describes partial.bit, which is made for pr_0, and nothing uses the
// IP of the region.
let updated = unsafe {
    overlay.pr_download("pr_0", "partial.bit", Some(Path::new("partial.dtbo")))?
};
```

Pass `None` if there is no device tree overlay. In both cases, the device tree overlay that the previous
call loaded for this region is removed first.

## Use the returned overlay

The call returns a new [`Overlay`](../api/urynq/overlay/struct.Overlay.html). Only that one knows the IP
of the new region; their paths start with the region name:

```rust,ignore
let fir = updated.raw_ip("pr_0/fir_0")?;
```

Drivers for IP outside the region keep working, through either overlay. An interrupt of the region has to
be taken from the new overlay.

The PL clocks are not changed. Set them yourself if the new design needs other frequencies, with
[`set_pl_clock_mhz`](../api/urynq/overlay/struct.Overlay.html#method.set_pl_clock_mhz).
