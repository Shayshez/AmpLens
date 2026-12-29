#!/usr/bin/env python3
"""Rebuild data/amp_types.json from a fractal-probe log.

After a firmware update: run "Probe FM9.command" (or `fractal-probe listen > probe-log.txt`),
press the Block Definitions refresh button in FM9-Edit, close the probe, then:

    python3 tools/amp_types_from_log.py probe-log.txt data/amp_types.json
"""
import json, sys

def unpack(sept):
    acc = bits = 0
    out = bytearray()
    for s in sept:
        acc = (acc << 7) | (s & 0x7F); bits += 7
        while bits >= 8:
            bits -= 8; out.append((acc >> bits) & 0xFF)
        acc &= (1 << bits) - 1
    return bytes(out).split(b"\0")[0].decode("latin1").strip()

def main(log, out, block=58, param=10):
    names = []
    for line in open(log, encoding="latin1"):
        try:
            b = [int(x, 16) for x in line.split("  ->")[0].split()]
        except ValueError:
            continue
        if len(b) > 22 and b[0] == 0xF0 and b[1:4] == [0, 1, 0x74] and b[5] == 0x01 and b[6] == 0x1F:
            if (b[8] | b[9] << 7) == block and (b[10] | b[11] << 7) == param:
                names.append(unpack(b[21:-2]))
    if not names:
        sys.exit("no amp type strings found (did the editor refresh its block definitions while recording?)")
    # A refresh may be recorded more than once; keep the first complete pass.
    seen, first = set(), []
    for n in names:
        if n in seen:
            break
        seen.add(n); first.append(n)
    doc = {"schema": 1,
           "about": "Amp type list in the unit's internal order: the value of Amp block parameter 10 is an index into this list.",
           "source": f"Read from {log} via FM9-Edit's block definition refresh.",
           "block": block, "param": param, "names": first}
    json.dump(doc, open(out, "w"), indent=1)
    print(f"{len(first)} amp types -> {out}")

if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2])
