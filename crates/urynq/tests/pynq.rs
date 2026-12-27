//! Compares what we read from handoff files with what PYNQ reads from them.
//!
//! The references are made by `pynq_reference.py`. To check other designs, put their `.hwh` and
//! `.json` files in a directory and set `URYNQ_TEST_DESIGNS` to it.

use std::{env, fs, path::Path};

use serde_json::Value;
use urynq::{hwh::SegmentKind, Design};

#[test]
fn resizer() {
    compare(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/resizer.hwh"));
}

/// A small design written for this test: interrupts through `xlconcat` and `axi_intc`, and PS GPIO
/// through `xlslice`.
#[test]
fn wiring() {
    compare(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/wiring.hwh"));
}

#[test]
fn extra_designs() {
    let Some(dir) = env::var_os("URYNQ_TEST_DESIGNS") else { return };
    let mut count = 0;
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "hwh") {
            compare(&path);
            count += 1;
        }
    }
    assert!(count > 0, "no designs found");
}

fn compare(hwh: &Path) {
    let design = Design::from_file(hwh).unwrap();
    let json = fs::read_to_string(hwh.with_extension("json")).unwrap();
    let pynq: Value = serde_json::from_str(&json).unwrap();

    assert_eq!(design.processor().unwrap().path, pynq["processor"]);

    // The same IP, no more and no less.
    let of_kind = |kind| {
        let mut paths: Vec<_> = design
            .addressable()
            .filter(|m| m.segments.iter().any(|s| s.kind == kind))
            .map(|m| m.path.as_str())
            .collect();
        paths.sort_unstable();
        paths
    };
    let ip = pynq["ip"].as_object().unwrap();
    let mut expected: Vec<_> = ip.keys().map(String::as_str).collect();
    expected.sort_unstable();
    assert_eq!(of_kind(SegmentKind::Register), expected);

    for (path, expected) in ip {
        let module = design.module(path).unwrap();
        // PYNQ drops everything after the second number of the version.
        let vlnv = expected["vlnv"].as_str().unwrap();
        assert!(module.vlnv.matches(vlnv), "{path}: {} is not {vlnv}", module.vlnv);

        // PYNQ keeps one address range for each IP; it has to be one of ours.
        let interface = expected["interface"].as_str().unwrap();
        let segment = module.segment(interface).unwrap();
        assert_eq!((segment.base, segment.size), range(expected), "{path}");

        // PYNQ mixes in the parameters of the interfaces, which can replace those of the IP.
        for (name, value) in module.parameters.iter() {
            if !module.interfaces.iter().any(|i| i.parameters.contains(name)) {
                assert_eq!(expected["parameters"][name], value, "{path} {name}");
            }
        }

        let registers = expected["registers"].as_object().unwrap();
        assert_eq!(segment.registers.len(), registers.len(), "{path}");
        for (name, expected) in registers {
            let register = segment.register(name).unwrap();
            assert_eq!(expected["offset"], register.offset, "{path} {name}");
            assert_eq!(expected["width"], register.width, "{path} {name}");
            let fields = expected["fields"].as_object().unwrap();
            assert_eq!(register.fields.len(), fields.len(), "{path} {name}");
            for (field, expected) in fields {
                let field = register.field(field).unwrap();
                assert_eq!(*expected, serde_json::json!([field.offset, field.width]), "{path} {name}");
            }
        }
    }

    let memories = pynq["memory"].as_array().unwrap();
    for expected in memories {
        let module = design.module(expected["path"].as_str().unwrap()).unwrap();
        assert!(
            module.segments.iter().any(|s| s.kind == SegmentKind::Memory
                && expected["interface"] == s.interface
                && range(expected) == (s.base, s.size)),
            "{expected}"
        );
    }
    assert_eq!(of_kind(SegmentKind::Memory).is_empty(), memories.is_empty());

    let interrupts = design.interrupts().unwrap();
    let lines = |found: &std::collections::BTreeMap<String, urynq::hwh::InterruptLine>| -> Value {
        let entry = |l: &urynq::hwh::InterruptLine| {
            serde_json::json!([l.controller.as_deref().unwrap_or(""), l.index, l.raw_irq])
        };
        found.iter().map(|(name, l)| (name.clone(), entry(l))).collect::<serde_json::Map<_, _>>().into()
    };
    assert_eq!(lines(&interrupts.pins), pynq["interrupt_pins"]);
    assert_eq!(lines(&interrupts.controllers), pynq["interrupt_controllers"]);

    let gpio: serde_json::Map<String, Value> = design
        .gpio()
        .into_iter()
        .map(|(name, line)| {
            let mut pins = line.pins;
            pins.sort();
            (name, serde_json::json!([line.index, pins]))
        })
        .collect();
    assert_eq!(Value::from(gpio), pynq["gpio"]);

    for (clock, expected) in design.pl_clocks().unwrap().iter().zip(pynq["clocks"].as_array().unwrap()) {
        let ours =
            serde_json::json!([clock.enabled, clock.mhz, clock.divisors[0], clock.divisors[1], clock.source]);
        assert_eq!(ours, *expected);
    }
}

fn range(value: &Value) -> (u64, u64) {
    (value["base"].as_u64().unwrap(), value["size"].as_u64().unwrap())
}
