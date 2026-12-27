#!/usr/bin/env python3
"""Writes what PYNQ reads from a handoff file, for tests/pynq.rs to compare with.

Usage: pynq_reference.py DESIGN.hwh...    (needs: pip install pynqmetadata 'pycparser<3')

Creates DESIGN.json next to each handoff file.
"""

import json
import pathlib
import sys

from pynqmetadata.frontends import Metadata
from pynqmetadata.views.runtime import RuntimeMetadataParser


def registers(entry):
    return {
        name: {
            "offset": reg["address_offset"],
            "width": reg["size"],
            "fields": {n: [f["bit_offset"], f["bit_width"]] for n, f in reg["fields"].items()},
        }
        for name, reg in entry["registers"].items()
    }


for path in map(pathlib.Path, sys.argv[1:]):
    pynq = RuntimeMetadataParser(Metadata(input=str(path)))
    reference = {
        "processor": pynq.ps_name,
        "ip": {
            name: {
                "vlnv": ip["type"],
                "interface": ip["mem_id"],
                "base": ip["phys_addr"],
                "size": ip["addr_range"],
                "parameters": ip["parameters"],
                "registers": registers(ip),
            }
            for name, ip in pynq.ip_dict.items()
            if name != pynq.ps_name
        },
        "memory": [
            {"path": m["fullpath"], "interface": m["mem_id"], "base": m["phys_addr"], "size": m["addr_range"]}
            for m in pynq.mem_dict.values()
        ],
        "interrupt_pins": {
            name: [pin.get("controller", pin.get("parent", "")), pin["index"], pin.get("raw_irq")]
            for name, pin in pynq.interrupt_pins.items()
        },
        "interrupt_controllers": {
            name: [c.get("parent", c.get("controller", "")), c["index"], c.get("raw_irq")]
            for name, c in pynq.interrupt_controllers.items()
        },
        "gpio": {name: [g["index"], sorted(g["pins"])] for name, g in pynq.gpio_dict.items()},
        "clocks": [
            [bool(c["enable"]), c["frequency"], c["divisor0"], c["divisor1"], c["src_sel"]]
            for _, c in sorted(pynq.clock_dict.items())
        ],
    }
    path.with_suffix(".json").write_text(json.dumps(reference, indent=1, sort_keys=True) + "\n")
