use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
};

use super::*;
use crate::{drivers::microblaze::tests as mb, gpio::Direction, Mmio};

const CMD: usize = MAILBOX_OFFSET + MAILBOX_PY2IOP_CMD_OFFSET;
const ADDR: usize = MAILBOX_OFFSET + MAILBOX_PY2IOP_ADDR_OFFSET;
const DATA: usize = MAILBOX_OFFSET + MAILBOX_PY2IOP_DATA_OFFSET;

/// Runs `test` while `program` answers the commands, as the MicroBlaze would.
fn with_program(mut program: impl FnMut(&Mmio, u32) + Send + 'static, test: impl FnOnce(&Overlay)) {
    let overlay = Overlay::simulated(mb::DESIGN.parse().unwrap());
    let memory =
        overlay.map(&overlay.design().module("iop_pmoda/mb_bram_ctrl").unwrap().segments[0]).unwrap();
    let done = Arc::new(AtomicBool::new(false));
    let stop = done.clone();
    let worker = thread::spawn(move || {
        while !stop.load(Ordering::SeqCst) {
            let command = memory.read(CMD).unwrap();
            if command != 0 {
                program(&memory, command);
                memory.write(CMD, 0).unwrap();
            }
            thread::yield_now();
        }
    });
    test(&overlay);
    done.store(true, Ordering::SeqCst);
    worker.join().unwrap();
}

#[test]
fn commands_of_the_adc_and_dac() {
    let program = mb::program("adc");
    with_program(
        |memory, command| {
            if command == 0x55 {
                memory.write_words(MAILBOX_OFFSET, &[1.25f32.to_bits(), 0, 0.5f32.to_bits()]).unwrap();
            } else {
                memory.write(MAILBOX_OFFSET, command).unwrap();
            }
        },
        |overlay| {
            let adc = Adc::new(overlay, &mb::info(), &program).unwrap();
            assert_eq!(adc.read([true, false, true]).unwrap(), [1.25, 0.5]);
            drop(adc);
            let dac = Dac::new(overlay, &mb::info(), &program).unwrap();
            dac.write(2.5).unwrap();
            assert_eq!(dac.microblaze.read_mailbox(0).unwrap(), 4095 << 20 | 3);
            assert!(dac.write(2.6).is_err());
        },
    );
}

#[test]
fn developer_mode_reaches_the_pins() {
    let program = mb::program("devmode");
    let mut pins = 0;
    with_program(
        move |memory, command| {
            // Only the data register of the pins is kept.
            if memory.read(ADDR).unwrap() != 0x4000_0000 {
                return;
            }
            if command == command_word(true, 4, 1) {
                memory.write(DATA, pins).unwrap();
            } else {
                pins = memory.read(DATA).unwrap();
            }
        },
        |overlay| {
            let io = Io::new(overlay, &mb::info(), &program, 3, Direction::Out).unwrap();
            io.write(true).unwrap();
            assert!(io.read().is_err());
            assert_eq!(io.devmode.read_cmd(0x4000_0000).unwrap(), 1 << 3);
        },
    );
    assert_eq!(command_word(true, 4, 1), 0x10F);
}

#[test]
fn logs_wrap_around() {
    let program = mb::program("log");
    with_program(
        |_, _| {},
        |overlay| {
            let als = Als::new(overlay, &mb::info(), &program).unwrap();
            let memory = als.microblaze.mmio();
            let end = LOG_START + 4000;
            memory.write_words(end - 8, &[1, 2]).unwrap();
            memory.write_words(LOG_START, &[3, 4]).unwrap();
            als.microblaze.write_mailbox(8, &[end as u32 - 8, LOG_START as u32 + 4]).unwrap();
            assert_eq!(als.get_log().unwrap(), [1, 2, 3]);
        },
    );
}

#[test]
fn thermocouple_registers() {
    let register = 0xF000_0000 | 0x0000_FF00 | 1 << 16 | 1;
    assert_eq!(Tc1::thermocouple_temperature(register), -256.0);
    assert_eq!(Tc1::thermocouple_temperature(100 << 18), 25.0);
    assert_eq!(Tc1::junction_temperature(register), -1.0);
    assert_eq!(Tc1::alarm_flags(register), 0x1_0001);
}
