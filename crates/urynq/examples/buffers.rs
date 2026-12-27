//! Checks that buffers work on a board, and times them. Run as root. It does not need an overlay.

use std::{error::Error, hint::black_box, time::Instant};

use urynq::{Buffer, Memory};

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let memory = Memory::open()?;
    for len in [1 << 10, 1 << 16, 1 << 20] {
        println!("{len} bytes");
        measure("cached", memory.alloc(len)?)?;
        measure("uncached", memory.alloc_uncached(len)?)?;
    }
    Ok(())
}

fn measure(name: &str, mut buffer: Buffer<u8>) -> Result<(), Box<dyn Error>> {
    let len = buffer.len();
    let mut copy = vec![0; len];
    for (i, byte) in buffer.iter_mut().enumerate() {
        *byte = i as u8;
    }
    buffer.sync_to_device(0..len)?;
    buffer.sync_from_device(0..len)?;
    copy.copy_from_slice(&buffer);
    if copy.iter().enumerate().any(|(i, &byte)| byte != i as u8) {
        return Err("the buffer does not hold what was written to it".into());
    }

    let to_device = time(|| buffer.sync_to_device(0..len));
    let from_device = time(|| buffer.sync_from_device(0..len));
    let read = time(|| {
        // Without this, the caches would still hold the data from the last round.
        buffer.sync_from_device(0..len)?;
        black_box(&mut copy).copy_from_slice(&buffer);
        Ok(())
    });
    println!(
        "  {name:<9} at {:#011x}: sync to device {to_device:.0} ns, from device {from_device:.0} ns, \
         sync and copy out {read:.0} ns",
        buffer.phys_addr()
    );
    Ok(())
}

/// The median time in nanoseconds.
fn time(mut f: impl FnMut() -> urynq::Result<()>) -> f64 {
    let mut samples: Vec<f64> = (0..201)
        .map(|_| {
            let start = Instant::now();
            f().expect("the buffer can be synchronised");
            start.elapsed().as_secs_f64() * 1e9
        })
        .collect();
    samples.sort_by(f64::total_cmp);
    samples[100]
}
