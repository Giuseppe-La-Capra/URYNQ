//! An application that loads an overlay and drives its IP.
//!
//! On the board:   urynq-app design.bit
//! On a computer:  urynq-app --simulate design.hwh
//!
//! With `--simulate`, registers are ordinary memory, so the program runs anywhere; nothing is loaded.
//! Further arguments are yours to use.

mod my_ip;

use std::process::ExitCode;

use urynq::{Design, Overlay};

use crate::my_ip::MyIp;

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let overlay = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        // SAFETY: the .hwh next to the bitstream describes it, and nothing else uses the programmable
        // logic while this program runs.
        ["--simulate", hwh, ..] => Design::from_file(hwh).map(Overlay::simulated),
        [bit, ..] if !bit.starts_with('-') => unsafe { Overlay::load(bit) },
        _ => {
            eprintln!("usage: urynq-app DESIGN.bit | urynq-app --simulate DESIGN.hwh");
            return ExitCode::FAILURE;
        }
    };
    match overlay.and_then(|overlay| run(&overlay)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(overlay: &Overlay) -> urynq::Result<()> {
    // Everything in the design, as PYNQ's `ip_dict`.
    for module in overlay.design().addressable() {
        println!("{} ({})", module.path, module.vlnv);
    }

    // A driver for each IP of a type, as PYNQ binds `DefaultIP` subclasses.
    for (path, mut ip) in overlay.find::<MyIp>()? {
        ip.start()?;
        println!("{path}: version {:#x}", ip.version());
    }
    Ok(())
}
