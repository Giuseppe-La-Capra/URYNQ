//! Lists what a handoff file describes, or times reads of one register on a board.
//!
//! ```text
//! inspect DESIGN.hwh                          list the IP and the clocks
//! inspect DESIGN.hwh IP INTERFACE OFFSET      time reads of a register (as root, on the board)
//! ```
//!
//! The second form needs the overlay to be loaded already, for example by PYNQ. It only reads, but
//! choose a register that has no side effects when read.

use std::{env, error::Error, hint::black_box, time::Instant};

use urynq::Design;

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [hwh] => list(&Design::from_file(hwh)?),
        [hwh, ip, interface, offset] => time_reads(&Design::from_file(hwh)?, ip, interface, offset),
        _ => Err("usage: inspect DESIGN.hwh [IP INTERFACE OFFSET]".into()),
    }
}

fn list(design: &Design) -> Result<(), Box<dyn Error>> {
    println!("{} for {}", design.name, design.board.as_deref().unwrap_or(&design.device));
    for module in design.modules() {
        println!("\n{} ({})", module.path, module.vlnv);
        for s in &module.segments {
            println!("  {:#012x} {:>#10x}  {:<12} {:?}", s.base, s.size, s.interface, s.kind);
        }
    }
    println!();
    match design.pl_clocks() {
        Ok(clocks) => {
            for (i, clock) in clocks.iter().enumerate().filter(|(_, c)| c.enabled) {
                println!("PL clock {i}: {} MHz", clock.mhz.map_or("unknown".into(), |f| f.to_string()));
            }
        }
        Err(e) => println!("PL clocks: {e}"),
    }
    Ok(())
}

fn time_reads(design: &Design, ip: &str, interface: &str, offset: &str) -> Result<(), Box<dyn Error>> {
    let offset = match offset.strip_prefix("0x") {
        Some(hex) => usize::from_str_radix(hex, 16)?,
        None => offset.parse()?,
    };
    let segment = design.module(ip)?.segment(interface)?;
    // SAFETY: the user states that this design is loaded by asking for a measurement.
    let reg = unsafe { segment.map()? }.reg(offset)?;
    println!("{ip} {interface} + {offset:#x} = {:#010x}", reg.read());

    const BATCH: u32 = 1000;
    let mut samples: Vec<f64> = (0..1000)
        .map(|_| {
            let start = Instant::now();
            for _ in 0..BATCH {
                black_box(reg.read());
            }
            start.elapsed().as_secs_f64() * 1e9 / f64::from(BATCH)
        })
        .collect();
    samples.sort_by(f64::total_cmp);
    println!("read: {:.1} ns median, {:.1} ns worst batch", samples[500], samples[999]);
    Ok(())
}
