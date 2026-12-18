import json
from pathlib import Path
import struct

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs/research/compiler-review-2026-10-01/counterexamples.json"


def f32(value):
    return struct.unpack("<f", struct.pack("<f", value))[0]


def bits(value):
    return f"0x{struct.unpack('<I', struct.pack('<f', value))[0]:08x}"


def main():
    large = f32(1e20)
    ordered = f32(f32(f32(0.0 + large) - large) + 1.0)
    tree = f32(large + f32(-large + 1.0))
    assert ordered == 1.0 and tree == 0.0
    a, b = f32(1.0 + 2.0 ** -23), f32(1.0 - 2.0 ** -23)
    separate = f32(f32(a * b) - 1.0)
    fused = f32(a * b - 1.0)
    assert separate == 0.0 and fused == -(2.0 ** -46)
    tiny = struct.unpack("<f", struct.pack("<I", 1))[0]
    decay = f32(0.99995)
    following = f32(tiny * decay)
    assert following == tiny and following != 0.0
    pi, frequency, sample_rate = f32(3.141592653589793), f32(9.0), f32(48000.0)
    original = f32(f32(f32(2.0 * pi) * frequency) / sample_rate)
    factored = f32(frequency * f32(f32(2.0 * pi) / sample_rate))
    assert original != factored
    records = [
        {
            "id": "RCE01", "topics": ["C15", "C25", "C36"],
            "rejected_claim": "A tree reduction always preserves an ordered source voice sum",
            "inputs": [bits(large), bits(-large), bits(1.0)],
            "source_left_fold_from_positive_zero": bits(ordered), "tree_reduction": bits(tree),
        },
        {
            "id": "RCE02", "topics": ["C03", "C11", "C23", "C24"],
            "rejected_claim": "FMA contraction preserves separately rounded multiply and subtract",
            "inputs": [bits(a), bits(b), bits(-1.0)],
            "separate_rounding": bits(separate), "single_rounding": bits(fused),
        },
        {
            "id": "RCE03", "topics": ["C26"],
            "rejected_claim": "Multiplying a positive binary32 state by 0.99995 always eventually reaches zero under gradual underflow",
            "inputs": [bits(tiny), bits(decay)], "next_state": bits(following),
            "scope": "Gradual-underflow counterexample to the research assertion. The actual compiler uses FTZ/DAZ; this is not its adopted floating-point mode.",
        },
        {
            "id": "RCE04", "topics": ["C13", "C21"],
            "rejected_claim": "Hoisting (2*pi)/sample_rate out of ((2*pi)*frequency)/sample_rate is exact binary32 invariant motion",
            "inputs": [bits(pi), bits(frequency), bits(sample_rate)],
            "source_rounding": bits(original), "factored_rounding": bits(factored),
        },
    ]
    result = {
        "schema": 1, "date": "2026-10-01", "status": "PASS", "counterexamples": records,
        "method": "Python binary64 arithmetic followed by explicit struct binary32 rounding. Chosen values have exact intermediate sums/products for the reduction, FMA and underflow witnesses; coefficient divisions are far enough apart to expose distinct rounded outputs. These four witnesses disprove universal equality claims; they are not a general independent IEEE754 oracle.",
        "policy_scope": "RCE01, RCE02 and RCE04 use normal operands/results (except zero), so FTZ/DAZ does not change these witnesses. RCE03 deliberately examines the rejected gradual-underflow claim.",
    }
    OUT.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
