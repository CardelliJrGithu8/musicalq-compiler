import argparse
from copy import deepcopy
from fractions import Fraction
from hashlib import sha256
import json
import math
from pathlib import Path
from statistics import median
import struct
from tempfile import TemporaryDirectory


ROOT = Path(__file__).resolve().parents[1]
DECLARATION = ROOT / "docs/development/C006/declaration.json"
COMPARISONS = (
    "scratch-allocated",
    "scratch-llvm",
    "scratch-control",
    "allocated-control",
    "llvm-control",
)
ARMS = (
    ("native", "native-allocated"),
    ("native", "llvm"),
    ("native", "native"),
    ("native-allocated", "native-allocated"),
    ("llvm", "llvm"),
)
WORKLOADS = ("gain", "decay", "recurrence", "pressure", "held-out")
SHAPES = (("block", 127, 128), ("block", 4096, 16), ("tick", 4096, 16))
PASS = "conditional_batch_average_cost_advantage"


class ProtocolError(ValueError):
    pass


def require(condition, message):
    if not condition:
        raise ProtocolError(message)


def integer(value, message, minimum=0):
    require(type(value) is int and value >= minimum, message)
    return value


def percentile(values, percent):
    require(bool(values), "Cannot take percentile of empty data")
    ordered = sorted(values)
    return ordered[(len(ordered) * percent + 99) // 100 - 1]


def groups(samples, rounds=2, pairs=32):
    require(len(samples) == rounds * pairs, "Wrong measured pair count")
    result = {(r, first): [] for r in range(rounds) for first in ("a", "b")}
    seen = set()
    for sample in samples:
        r = integer(sample["round"], "Invalid round")
        p = integer(sample["pair"], "Invalid pair")
        require(r < rounds and p < pairs, "Pair outside declared range")
        require((r, p) not in seen, "Duplicate measured pair")
        seen.add((r, p))
        first = "a" if (r + p) % 2 == 0 else "b"
        require(sample["first"] == first, "Arm ordering violates round-plus-pair parity")
        for arm in ("a", "b"):
            integer(sample[f"{arm}_ticks"], "Invalid batch duration")
        result[r, first].append(sample)
    require(all(len(values) == pairs // 2 for values in result.values()), "Unbalanced order strata")
    return result


def comparison(samples, frequency, calls, floor):
    details = []
    for (r, first), values in groups(samples).items():
        a = [sample["a_ticks"] for sample in values]
        b = [sample["b_ticks"] for sample in values]
        ratios = [Fraction(sample["b_ticks"], sample["a_ticks"]) for sample in values if sample["a_ticks"] > 0]
        details.append({"round": r, "first": first, "pairs": len(values),
                        "a_median_batch_ticks": median([Fraction(value) for value in a]),
                        "b_median_batch_ticks": median([Fraction(value) for value in b]),
                        "paired_b_over_a_median": median(ratios) if ratios else None})
    a = [sample["a_ticks"] for sample in samples]
    b = [sample["b_ticks"] for sample in samples]
    zero_count = sum(value == 0 for value in a + b)
    scale = 1e9 / integer(frequency, "Invalid QPC frequency", 1) / integer(calls, "Invalid batch calls", 1)
    return {"clock_resolved": zero_count == 0 and all(value[key] >= floor for value in details
            for key in ("a_median_batch_ticks", "b_median_batch_ticks")),
            "zero_batch_intervals": zero_count, "strata": details,
            "a_median_batch_average_callback_ns": median(a) * scale,
            "b_median_batch_average_callback_ns": median(b) * scale,
            "a_p99_batch_ticks": percentile(a, 99), "b_p99_batch_ticks": percentile(b, 99)}


def largest_bias(controls):
    values = [value["paired_b_over_a_median"] for control in controls for value in control["strata"]]
    return max((abs(value - 1) for value in values if value is not None), default=None)


def classify(analyzed, candidate_index, relevant_controls, rules):
    all_controls = analyzed[2:]
    bias = largest_bias([analyzed[index] for index in relevant_controls])
    all_bias = largest_bias(all_controls)
    ceiling = min(Fraction(str(rules["meaningful_ratio_ceiling"])),
                  1 - Fraction(str(rules["control_bias_multiplier"])) * bias) if bias is not None else None
    ratios = [value["paired_b_over_a_median"] for value in analyzed[candidate_index]["strata"]]
    resolved = all(value["clock_resolved"] for value in analyzed)
    if not resolved:
        status = "unresolved_clock"
    elif all_bias is None or all_bias > Fraction(str(rules["maximum_control_absolute_ratio_bias"])):
        status = "rejected_unstable_identical_path_controls"
    elif any(value is None or value >= 1 for value in ratios):
        status = "rejected_order_or_round_reversal"
    elif ceiling is None or not all(value < ceiling for value in ratios):
        status = "rejected_declared_margin"
    else:
        status = PASS
    return {"classification": status, "all_five_comparisons_clock_resolved": resolved,
            "largest_all_control_stratum_absolute_ratio_bias": all_bias,
            "largest_relevant_control_stratum_absolute_ratio_bias": bias,
            "strict_ratio_ceiling": ceiling,
            "candidate_comparison": COMPARISONS[candidate_index],
            "relevant_controls": [COMPARISONS[index] for index in relevant_controls]}


def classify_case(samples, frequency, calls, floor, rules):
    analyzed = [comparison(values, frequency, calls, floor) for values in samples]
    return {"native_allocated": classify(analyzed, 0, (2, 3), rules),
            "llvm_o3": classify(analyzed, 1, (2, 4), rules),
            "comparisons": {name: value for name, value in zip(COMPARISONS, analyzed)}}


def repeat_classification(statuses):
    require(len(statuses) == 3, "Repeat classification requires three frozen runs")
    return "conditional_repeatable_batch_average_cost_advantage" if all(value == PASS for value in statuses) else "not_established_across_all_three_runs"


def validate_declaration(rules):
    fixed = {"rounds": 2, "pairs_per_round": 32, "warmup_pairs_per_round": 16,
             "empty_clock_samples": 1024, "minimum_stratum_median_ticks": 32,
             "minimum_stratum_median_over_empty_p95": 32,
             "maximum_control_absolute_ratio_bias": 0.03, "meaningful_ratio_ceiling": 0.95,
             "control_bias_multiplier": 2, "sample_rate_hz": 48000, "events_per_callback": 0,
             "llvm_opt": 3, "comparisons": list(COMPARISONS),
             "backends": ["native", "native-allocated", "llvm"],
             "workloads": list(WORKLOADS), "run_layouts": ["forward", "reverse", "forward"],
             "modes_shapes": [{"mode": mode, "frames": frames, "batch_calls": calls}
                              for mode, frames, calls in SHAPES]}
    integer(rules["revision"], "Invalid method revision", 1)
    for key, value in fixed.items():
        require(rules[key] == value, f"C006 declaration disagrees with fixed analyzer method: {key}")
    return rules


def serializable(value):
    if isinstance(value, Fraction):
        return float(value)
    if isinstance(value, dict):
        return {key: serializable(item) for key, item in value.items()}
    if isinstance(value, (tuple, list)):
        return [serializable(item) for item in value]
    return value


def arithmetic_self_tests(rules):
    def samples(a, b):
        return [{"round": r, "pair": p, "first": "a" if (r + p) % 2 == 0 else "b",
                 "a_ticks": a, "b_ticks": b} for r in range(2) for p in range(32)]

    base = [samples(10000, 5000), samples(10000, 7500), samples(10000, 10000),
            samples(5000, 5000), samples(7500, 7500)]

    def classify_one(data, floor=32):
        return classify_case(data, 10000000, 128, floor, rules)

    def expect(data, wanted, target="native_allocated", floor=32):
        got = classify_one(data, floor)[target]["classification"]
        require(got == wanted, f"Constructed control got {got}, expected {wanted}")

    expect(base, PASS)
    expect(base, PASS, "llvm_o3")
    floor_boundary = deepcopy(base)
    floor_boundary[0] = samples(64, 32)
    expect(floor_boundary, PASS)
    equality = deepcopy(base)
    equality[0] = samples(10000, 9500)
    expect(equality, "rejected_declared_margin")
    low = deepcopy(base)
    low[0] = samples(31, 16)
    expect(low, "unresolved_clock")
    expect(base, "unresolved_clock", floor=10001)
    zero = deepcopy(base)
    zero[4][0]["b_ticks"] = 0
    expect(zero, "unresolved_clock")
    reversal = deepcopy(base)
    for value in reversal[0]:
        if value["round"] == 1 and value["first"] == "b":
            value["b_ticks"] = 10000
    expect(reversal, "rejected_order_or_round_reversal")
    biased = deepcopy(base)
    biased[4] = samples(10000, 10301)
    expect(biased, "rejected_unstable_identical_path_controls")
    boundary = deepcopy(base)
    boundary[3] = samples(10000, 10300)
    expect(boundary, PASS)
    margin = deepcopy(boundary)
    margin[0] = samples(10000, 9450)
    expect(margin, "rejected_declared_margin")
    margin[0] = samples(10000, 9400)
    expect(margin, "rejected_declared_margin")
    margin[0] = samples(10000, 9399)
    expect(margin, PASS)
    require(classify_one(margin)["llvm_o3"]["strict_ratio_ceiling"] == Fraction(95, 100),
            "LLVM margin incorrectly uses allocated control bias")
    for mutation in ("parity", "duplicate", "missing_pair"):
        broken = deepcopy(base)
        if mutation == "parity":
            broken[0][0]["first"] = "b"
        elif mutation == "duplicate":
            broken[0][1] = deepcopy(broken[0][0])
        else:
            broken[0].pop()
        try:
            classify_one(broken)
        except ProtocolError:
            continue
        raise ProtocolError(f"Constructed {mutation} protocol fault was accepted")
    require(repeat_classification([PASS] * 3) == "conditional_repeatable_batch_average_cost_advantage",
            "Positive repeat control failed")
    require(repeat_classification([PASS, "rejected_declared_margin", PASS]) == "not_established_across_all_three_runs",
            "A failing repeat was accepted")
    require(percentile([1, 2, 3, 4], 95) == 4, "Nearest-rank percentile arithmetic failed")
    paired = samples(100, 50)
    for value in paired:
        value["a_ticks"] = 100 if value["pair"] % 4 < 2 else 10000
        value["b_ticks"] = 50 if value["a_ticks"] == 100 else 10000
    require(all(value["paired_b_over_a_median"] == Fraction(3, 4)
                for value in comparison(paired, 10000000, 128, 32)["strata"]),
            "Median of paired ratios was replaced by ratio of aggregate medians")


def hex_value(value, label, allow_zero=False, digits=16):
    require(type(value) is str and value.startswith("0x") and len(value) == digits + 2,
            f"Invalid fixed-width hexadecimal {label}")
    try:
        parsed = int(value[2:], 16)
    except ValueError as error:
        raise ProtocolError(f"Invalid hexadecimal {label}") from error
    require(parsed >= (0 if allow_zero else 1), f"Zero {label}")
    return parsed


def fingerprint(value, label):
    require(type(value) is str, f"Invalid {label} fingerprint")
    text = value[2:] if value.startswith("0x") else value
    require(len(text) == 16, f"Invalid {label} fingerprint length")
    try:
        int(text, 16)
    except ValueError as error:
        raise ProtocolError(f"Invalid {label} fingerprint") from error
    return text.lower()


def input_bytes(frames, has_input):
    if not has_input:
        return b""
    random = 0x839e5731
    result = bytearray()
    for _ in range(frames):
        random = (random * 1664525 + 1013904223) & 0xffffffff
        value = (random >> 8) / 8388608 - 1
        result.extend(struct.pack("<f", value if value != 0 else 2 ** -24))
    return bytes(result)


def fnv1a64(data):
    value = 0xcbf29ce484222325
    for byte in data:
        value = ((value ^ byte) * 0x100000001b3) & 0xffffffffffffffff
    return f"{value:016x}"


def alignment(record, pointer, label):
    for modulus in (16, 64, 4096):
        require(type(record[f"mod{modulus}"]) is int and record[f"mod{modulus}"] == pointer % modulus,
                f"Incorrect {label} alignment modulo {modulus}")


def summary(record, values, label):
    require(record["count"] == len(values), f"Incorrect {label} summary count")
    require(bool(values), f"Empty {label} summary")
    wanted = {"median": median(values), "p95": percentile(values, 95),
              "p99": percentile(values, 99), "max": max(values)}
    for key, expected in wanted.items():
        actual = record[key]
        require(type(actual) in (int, float) and math.isfinite(actual), f"Nonfinite {label} {key}")
        require(math.isclose(actual, float(expected), rel_tol=1e-12, abs_tol=1.1e-6),
                f"Incorrect {label} {key} arithmetic")


def measurement(record, selected_cpu, label):
    start = integer(record["start_tick"], f"Invalid {label} QPC start")
    end = integer(record["end_tick"], f"Invalid {label} QPC end")
    ticks = integer(record["batch_ticks"], f"Invalid {label} QPC duration")
    require(end >= start and end - start == ticks, f"Inconsistent {label} QPC interval")
    for endpoint in ("start_cpu", "end_cpu"):
        require(integer(record[endpoint], f"Invalid {label} CPU") == selected_cpu,
                f"{label} endpoint escaped pinned processor")
    return ticks


def validate_affinity(record):
    require(integer(record["active_processor_groups"], "Invalid group count", 1) == 1 and
            integer(record["selected_group"], "Invalid selected group") == 0,
            "C006 requires one processor group and a pinned group-zero processor")
    require(record["policy"] == "pinned benchmark thread only", "C006 requires thread pinning")
    cpu = integer(record["selected_processor"], "Invalid pinned processor")
    require(cpu < 64, "Pinned processor is outside one-group mask")
    selected = hex_value(record["selected_thread_mask"], "selected thread mask")
    process = hex_value(record["process_mask"], "process mask")
    system = hex_value(record["system_mask"], "system mask")
    original = hex_value(record["original_thread_mask"], "original thread mask")
    restored = hex_value(record["restored_thread_mask_readback"], "restored thread mask")
    require(selected == 1 << cpu and selected & ~process == 0 and process & ~system == 0,
            "Pinned processor/process mask is outside allowed masks")
    require(original == restored and record["restore_status"] == "restored and checked",
            "Original thread affinity was not checked after restoration")
    return cpu


def module_metadata(case):
    records = case["backend_modules"]
    require([record["backend"] for record in records] == ["native", "native-allocated", "llvm"],
            "Backend module metadata missing, reordered or duplicated")
    modules = {}
    all_contexts = set()
    for record in records:
        backend = record["backend"]
        require(type(record["dll"]) is str and bool(record["dll"]), "Missing canonical DLL path")
        fingerprint(record["dll_fnv1a64"], "DLL")
        require(fingerprint(record["descriptor_fnv1a64"], "module descriptor") ==
                fingerprint(case["plan_descriptor_fnv1a64"], "case descriptor"), "Backend module does not share the case Plan descriptor")
        base = hex_value(record["module_base"], "module base")
        alignment(record["module_alignment"], base, "module base")
        for export in ("tick", "process", "query"):
            pointer = hex_value(record[f"{export}_pointer"], f"{export} export")
            rva = hex_value(record[f"{export}_rva"], f"{export} RVA", allow_zero=True)
            require(pointer == base + rva, f"{export} pointer differs from base plus RVA")
            alignment(record[f"{export}_alignment"], pointer, f"{export} export")
        words = integer(record["context_words"], "Invalid context words")
        states = integer(record["state_words"], "Invalid state words")
        integer(record["parameter_words"], "Invalid parameter words")
        require(words >= states, "Context is smaller than state prefix")
        contexts = record["contexts"]
        require([integer(context["slot"], "Invalid context slot") for context in contexts] == [0, 1], "Wrong context slots")
        for context in contexts:
            pointer = hex_value(context["context_pointer"], "prepared context")
            parameters = hex_value(context["parameters_pointer"], "prepared parameters")
            require(pointer % 4 == parameters % 4 == 0, "Prepared f32 buffers are unaligned")
            require(pointer not in all_contexts, "Prepared context reused by different arm instances")
            all_contexts.add(pointer)
            alignment(context["context_alignment"], pointer, "context")
            alignment(context["parameters_alignment"], parameters, "parameters")
        modules[backend] = record
    require(len({record["dll"] for record in records}) == 3, "Canonical backend DLL paths collide")
    require(len({record["module_base"] for record in records}) == 3, "Backend module bases collide")
    require(len({record["state_words"] for record in records}) == 1 and
            len({record["parameter_words"] for record in records}) == 1,
            "Backend state or parameter layouts disagree")
    return modules


def arm_binding(arm, backend, slot, case, module):
    require(arm["backend"] == backend and integer(arm["context_slot"], "Invalid measured slot") == slot, "Wrong backend or context slot")
    context = module["contexts"][slot]
    for field in ("context_pointer", "parameters_pointer"):
        require(arm[field] == context[field], f"Arm {field} differs from retained instance")
    for field in ("module_base", "tick_pointer", "process_pointer", "query_pointer"):
        require(arm[field] == module[field], f"Arm {field} differs from retained code")
    export = "process" if case["kernel"] == "block" else "tick"
    require(arm["entry_pointer"] == module[f"{export}_pointer"] and arm["entry_rva"] == module[f"{export}_rva"],
            "Measured entry differs from declared mode")
    for field in ("input_pointer", "input_slice_pointer", "output_pointer"):
        require(arm[field] == case[field], f"Measured arm does not use case-shared {field}")


def parse_comparison(record, comparison_index, case_index, case, modules, cpu, frequency):
    require(record["name"] == COMPARISONS[comparison_index], "Unexpected comparison name")
    backends = ARMS[comparison_index]
    require((record["arm_a"], record["arm_b"]) == backends, "Unexpected comparison arm backends")
    raw_samples = record["samples"]
    require(len(raw_samples) == 64, "Wrong comparison pair count")
    normalized = []
    chronology = []
    for sample_index, sample in enumerate(raw_samples):
        r, p = divmod(sample_index, 32)
        require(integer(sample["round"], "Invalid measured round") == r and integer(sample["pair"], "Invalid measured pair") == p,
                "Comparison pair sequence missing, duplicated or reordered")
        order = comparison_index if r == 0 else 4 - comparison_index
        require(integer(sample["comparison_order_index"], "Invalid comparison order") == order, "Second-round comparison order did not reverse")
        sequence = case_index * 320 + r * 160 + order * 32 + p
        require(integer(sample["sequence"], "Invalid global sequence") == sequence, "Global measured sequence disagrees with declared order")
        values = {"round": r, "pair": p, "first": sample["first"]}
        for arm_index, name in enumerate(("a", "b")):
            backend = backends[arm_index]
            slot = r if name == "a" else 1 - r
            arm = sample[name]
            arm_binding(arm, backend, slot, case, modules[backend])
            values[f"{name}_ticks"] = measurement(arm, cpu, f"{case['case_id']} {record['name']} {name}")
        require(sample["first"] in ("a", "b"), "Invalid first arm")
        first = sample[sample["first"]]
        second = sample["b" if sample["first"] == "a" else "a"]
        require(first["end_tick"] <= second["start_tick"], "Measured arm intervals overlap or contradict first-arm ordering")
        chronology.append((sequence, first["start_tick"], second["end_tick"]))
        normalized.append(values)
    groups(normalized)
    require(record["endpoint_cpu_changes"] == 0, "Pinned measurement reports CPU migration")
    for name in ("a", "b"):
        values = [sample[f"{name}_ticks"] for sample in normalized]
        require(record[f"zero_{name}_batch_count"] == sum(value == 0 for value in values), "Incorrect zero-interval count")
        summary(record[f"{name}_batch_ticks"], values, f"{name} batch ticks")
        scale = 1e9 / frequency / case["callbacks_per_batch"]
        summary(record[f"{name}_batch_average_callback_ns"], [value * scale for value in values], f"{name} batch averages")
    ratios = [Fraction(sample["b_ticks"], sample["a_ticks"]) for sample in normalized if sample["a_ticks"] > 0]
    if ratios:
        summary(record["paired_b_over_a"], ratios, "paired B/A ratios")
    else:
        require(record["paired_b_over_a"] is None, "All-zero denominators require null ratio summary")
    return normalized, chronology


def parse_run(raw, rules):
    require(integer(raw["schema"], "Invalid schema", 1) == 1 and
            integer(raw["method_revision"], "Invalid revision", 1) == rules["revision"], "Wrong raw schema or method revision")
    require(raw["experiment"] == "C006 allocation under matched controls", "Wrong experiment")
    require(raw["layout"] in ("forward", "reverse"), "Unknown construction layout")
    require(raw["language_revision"] == "ef52a4ccac4463223e30ddf43c72fa12e3538d58", "Changed language dependency revision")
    require(raw["numerical_policy"] == "strict-f32-ftz-daz-0x9fc0", "Changed numerical contract")
    require(raw["thread_priority"] == raw["power_policy"] == "unchanged", "Priority/power policy changed")
    elapsed = raw["run_elapsed_seconds"]
    require(type(elapsed) in (int, float) and math.isfinite(elapsed) and 0 < elapsed <= rules["maximum_run_wall_seconds"],
            "Run elapsed time is outside the declared wall bound")
    for key in ("sample_rate_hz", "llvm_opt", "rounds", "pairs_per_round", "warmup_pairs_per_round", "events_per_callback"):
        require(integer(raw[key], f"Invalid metadata {key}") == rules[key], f"Raw metadata differs from declaration: {key}")
    frequency = integer(raw["qpc_frequency_hz"], "Invalid QPC frequency", 1)
    cpu = validate_affinity(raw["affinity"])
    clock = raw["empty_clock_ticks"]
    require(len(clock) == len(raw["empty_clock_samples"]) == rules["empty_clock_samples"], "Wrong empty-clock sample count")
    previous_end = None
    for ticks, record in zip(clock, raw["empty_clock_samples"]):
        require(integer(ticks, "Invalid empty-clock interval") == measurement(record, cpu, "empty-clock control"),
                "Empty-clock duration differs from raw interval")
        require(previous_end is None or previous_end <= record["start_tick"], "Empty-clock intervals overlap or reverse")
        previous_end = record["end_tick"]
    summary(raw["empty_clock_ticks_summary"], clock, "empty-clock ticks")
    floor = max(rules["minimum_stratum_median_ticks"],
                rules["minimum_stratum_median_over_empty_p95"] * max(1, percentile(clock, 95)))
    wanted = [(workload, mode, frames, calls) for workload in WORKLOADS for mode, frames, calls in SHAPES]
    require(raw["case_count"] == len(raw["cases"]) == len(wanted), "Missing, extra or duplicated case")
    seen = set()
    workload_modules = {}
    cases = []
    chronology = []
    timed_frames = warmup_frames = preflight_frames = 0
    for case_index, (case, expected) in enumerate(zip(raw["cases"], wanted)):
        workload, mode, frames, calls = expected
        key = (case["workload"], case["kernel"], case["frames"], case["callbacks_per_batch"])
        require(key == expected and key not in seen, "Case missing, duplicated or outside fixed measurement order")
        seen.add(key)
        require(case["case_id"] == f"{workload}-{mode}-{frames}", "Case ID disagrees with shape")
        horizon = frames * calls
        require(case["horizon_frames"] == case["verified_output_frames_per_path"] == horizon,
                "Preflight did not cover complete continuous batch horizon")
        require(case["preflight_paths"] == 12 and case["preflight_modes"] == ["tick", "block"] and
                case["preflight_context_slots"] == [0, 1], "Preflight did not cover all backend/slot/mode paths")
        require(case["all_horizon_outputs_states_finite"] is True, "Nonfinite preflight output or state")
        require(type(case["has_input"]) is bool and case["has_input"] == (workload != "decay"), "Wrong input/generator classification")
        source = Path(case["source_path"])
        require(source.name == f"{workload}.aud", "Source path differs from unchanged workload name")
        for field in ("source_fnv1a64", "plan_descriptor_fnv1a64", "input_fnv1a64", "expected_last_output_fnv1a64"):
            fingerprint(case[field], field)
        for field in ("plan_descriptor_path", "input_path", "reference_output_path", "reference_states_path"):
            require(type(case[field]) is str and bool(case[field]), f"Missing {field}")
        expected_input = input_bytes(frames, case["has_input"])
        require(fingerprint(case["input_fnv1a64"], "input") == fnv1a64(expected_input), "Input fingerprint differs from frozen LCG recipe")
        require(Path(case["input_path"]).read_bytes() == expected_input,
                "Retained input bytes differ from frozen recipe or generator-empty input")
        actual_input = hex_value(case["input_pointer"], "actual input", allow_zero=True)
        slice_input = hex_value(case["input_slice_pointer"], "input slice")
        output = hex_value(case["output_pointer"], "output buffer")
        require(actual_input == (slice_input if case["has_input"] else 0), "Generator/input pointer contract violated")
        require(slice_input % 4 == output % 4 == 0 and actual_input != output, "Misaligned or aliased benchmark buffers")
        alignment(case["input_alignment"], actual_input, "actual input")
        alignment(case["output_alignment"], output, "output")
        modules = module_metadata(case)
        if workload in workload_modules:
            require(modules == workload_modules[workload], "Retained backend instances changed across shapes")
        else:
            workload_modules[workload] = modules
        final_state = case["expected_final_state_bits"]
        require(len(final_state) == modules["native"]["state_words"], "Expected state witness has wrong length")
        for value in final_state:
            bits = hex_value(value, "final f32 state", allow_zero=True, digits=8)
            require(bits & 0x7f800000 != 0x7f800000, "Expected final state is nonfinite")
        if workload == "decay":
            require(case["decay_all_horizon_values_normal"] is True and len(final_state) == 1,
                    "Decay horizon lacks a complete normal-value preflight")
            require(0 < (int(final_state[0], 16) & 0x7f800000) < 0x7f800000, "Decay final state is not normal")
        else:
            require(case["decay_all_horizon_values_normal"] is None, "Unrelated workload carries decay normality result")
        require([record["name"] for record in case["comparisons"]] == list(COMPARISONS), "Missing or duplicated comparison")
        samples = []
        for index, record in enumerate(case["comparisons"]):
            normalized, intervals = parse_comparison(record, index, case_index, case, modules, cpu, frequency)
            samples.append(normalized)
            chronology.extend(intervals)
        timed_frames += horizon * 5 * 2 * 2 * 32
        warmup_frames += horizon * 5 * 2 * 2 * 16
        preflight_frames += horizon * 12
        identities = {"source_fnv1a64": fingerprint(case["source_fnv1a64"], "source"),
                      "input_fnv1a64": fingerprint(case["input_fnv1a64"], "input"),
                      "input_byte_count": len(expected_input),
                      "plan_descriptor_fnv1a64": fingerprint(case["plan_descriptor_fnv1a64"], "Plan descriptor"),
                      "expected_last_output_fnv1a64": fingerprint(case["expected_last_output_fnv1a64"], "final output"),
                      "expected_final_state_bits": final_state,
                      "dll_fnv1a64": {backend: fingerprint(module["dll_fnv1a64"], "DLL") for backend, module in modules.items()}}
        cases.append({"case_id": case["case_id"], "workload": workload, "kernel": mode,
                      "frames": frames, "callbacks_per_batch": calls, "horizon_frames": horizon,
                      "identities": identities, **classify_case(samples, frequency, calls, floor, rules)})
    require(timed_frames == raw["timed_source_frames_total"] == rules["timed_source_frames_per_run"], "Incorrect timed-frame budget")
    require(warmup_frames == raw["warmup_source_frames_total"] == rules["warmup_source_frames_per_run"], "Incorrect warmup-frame budget")
    require(preflight_frames == raw["verified_output_frames_total"], "Incorrect complete preflight-frame total")
    chronology.sort()
    require([value[0] for value in chronology] == list(range(4800)), "Missing or duplicated global measured sequence")
    require(all(previous[2] <= current[1] for previous, current in zip(chronology, chronology[1:])),
            "Measured pairs overlap or reverse their declared chronology")
    construction = [(workload, backend, slot) for workload in WORKLOADS
                    for backend in ("native", "native-allocated", "llvm") for slot in (0, 1)]
    if raw["layout"] == "reverse":
        construction.reverse()
    require(len(raw["construction_order"]) == len(construction), "Wrong retained-instance construction count")
    context_pointers = set()
    for index, (record, expected) in enumerate(zip(raw["construction_order"], construction)):
        workload, backend, slot = expected
        require(record["construction_index"] == index and
                (record["workload"], record["backend"], record["slot"]) == expected,
                "Complete workload/backend/slot construction order did not match layout")
        module = workload_modules[workload][backend]
        context = module["contexts"][slot]
        for field in ("dll", "module_base", "tick_pointer", "process_pointer", "query_pointer"):
            require(record[field] == module[field], "Construction metadata disagrees with retained module")
        for field in ("context_pointer", "parameters_pointer"):
            require(record[field] == context[field], "Construction metadata disagrees with retained context")
        context_pointers.add(record["context_pointer"])
    require(len(context_pointers) == 30, "Different retained instances reuse a context buffer")
    return {"schema": 1, "status": "RAW_PROTOCOL_AND_ARITHMETIC_VERIFIED", "method_revision": rules["revision"],
            "layout": raw["layout"], "qpc_frequency_hz": frequency, "selected_processor": cpu,
            "environment": {key: raw[key] for key in ("compiler", "language_revision", "rustc_version", "clang_version", "os", "arch", "processor_identifier")},
            "run_elapsed_seconds": elapsed,
            "affinity": raw["affinity"], "empty_clock_p95_ticks": percentile(clock, 95),
            "required_stratum_median_ticks": floor, "case_count": len(cases),
            "measured_pairs": len(chronology), "measured_batch_intervals": len(chronology) * 2,
            "measured_checked_callbacks": sum(case["callbacks_per_batch"] * 640 for case in cases),
            "timed_source_frames_total": timed_frames, "warmup_source_frames_total": warmup_frames,
            "verified_output_frames_total": preflight_frames, "cases": cases,
            "interpretation": "Conditional batch-average callback costs under frozen engineering gates. Exact rational paired ratios determine verdicts. No confidence interval, individual callback tail bound, backend ranking or default promotion. Raw identity/address attestations require the separate SHA256 recorder and source review."}


def checked_run(raw, rules):
    try:
        return parse_run(raw, rules)
    except (KeyError, TypeError, IndexError) as error:
        raise ProtocolError(f"Malformed raw record: {error}") from error


def analyze(path):
    path = Path(path)
    rules = validate_declaration(json.loads(DECLARATION.read_text(encoding="utf-8")))
    result = checked_run(json.loads(path.read_text(encoding="utf-8")), rules)
    result["raw_sha256"] = sha256(path.read_bytes()).hexdigest()
    result["declaration_sha256"] = sha256(DECLARATION.read_bytes()).hexdigest()
    return serializable(result)


def combine_runs(runs, rules):
    require(len(runs) == 3, "Exactly three declared runs are required")
    require([run["layout"] for run in runs] == rules["run_layouts"], "Run layouts are not forward/reverse/forward")
    require(len({run["selected_processor"] for run in runs}) == 1, "Runs did not use the same pinned processor")
    require(len({run["qpc_frequency_hz"] for run in runs}) == 1, "QPC frequency changed across the frozen campaign")
    require(all(run["environment"] == runs[0]["environment"] for run in runs), "Compiler/platform metadata changed across repeats")
    require(all(run["method_revision"] == rules["revision"] for run in runs), "Method revision changed between runs")
    expected_ids = [case["case_id"] for case in runs[0]["cases"]]
    require(all([case["case_id"] for case in run["cases"]] == expected_ids for run in runs), "Repeat case sets differ")
    cases = []
    for index, case_id in enumerate(expected_ids):
        repeated = [run["cases"][index] for run in runs]
        require(all(case["identities"] == repeated[0]["identities"] for case in repeated),
                f"Input/source/Plan/DLL/reference identities changed between repeats: {case_id}")
        verdict = {"case_id": case_id}
        for target in ("native_allocated", "llvm_o3"):
            statuses = [case[target]["classification"] for case in repeated]
            verdict[target] = {"classification": repeat_classification(statuses), "per_run_classifications": statuses}
        cases.append(verdict)
    return {"schema": 1, "status": "THREE_RUN_PROTOCOL_AND_ARITHMETIC_VERIFIED", "method_revision": rules["revision"],
            "run_layouts": rules["run_layouts"], "selected_processor": runs[0]["selected_processor"],
            "qpc_frequency_hz": runs[0]["qpc_frequency_hz"], "case_count": len(cases), "cases": cases,
            "interpretation": "Each repeat verdict requires exact-raw classification to pass in all three declared runs. Summary floats are not reclassified; candidate and LLVM comparisons remain independent. No retiming, ranking or default promotion."}


def analyze_runs(paths):
    require(len(paths) == 3 and len({str(Path(path).resolve()) for path in paths}) == 3,
            "Three distinct ordered raw result paths are required")
    rules = validate_declaration(json.loads(DECLARATION.read_text(encoding="utf-8")))
    runs = [analyze(path) for path in paths]
    result = combine_runs(runs, rules)
    result["raw_sha256"] = [run["raw_sha256"] for run in runs]
    result["declaration_sha256"] = sha256(DECLARATION.read_bytes()).hexdigest()
    result["runs"] = runs
    return result


def synthetic_run(layout, folder, failing_case=None):
    def hx(value):
        return f"0x{value:016x}"

    def align(value):
        return {f"mod{modulus}": value % modulus for modulus in (16, 64, 4096)}

    def stats(values):
        return serializable({"count": len(values), "median": median(values), "p95": percentile(values, 95),
                             "p99": percentile(values, 99), "max": max(values)})

    modules_by_workload = {}
    for wi, workload in enumerate(WORKLOADS):
        modules = []
        for bi, backend in enumerate(("native", "native-allocated", "llvm")):
            base = 0x10000000 + wi * 0x100000 + bi * 0x10000
            module = {"backend": backend, "dll": str(folder / f"{workload}-{backend}.dll"),
                      "dll_fnv1a64": f"{wi * 3 + bi + 1:016x}", "descriptor_fnv1a64": "0000000000000002", "module_base": hx(base),
                      "module_alignment": align(base), "context_words": 64,
                      "state_words": {"gain": 0, "decay": 1, "recurrence": 1, "pressure": 8, "held-out": 2}[workload],
                      "parameter_words": 1, "contexts": []}
            for export, rva in (("tick", 0x1000), ("process", 0x2000), ("query", 0x3000)):
                module[f"{export}_pointer"] = hx(base + rva)
                module[f"{export}_rva"] = hx(rva)
                module[f"{export}_alignment"] = align(base + rva)
            for slot in (0, 1):
                context = 0x20000000 + wi * 0x100000 + bi * 0x10000 + slot * 0x2000
                module["contexts"].append({"slot": slot, "context_pointer": hx(context),
                                           "parameters_pointer": hx(context + 0x1000),
                                           "context_alignment": align(context), "parameters_alignment": align(context + 0x1000)})
            modules.append(module)
        modules_by_workload[workload] = modules
    raw = {"schema": 1, "method_revision": 1, "experiment": "C006 allocation under matched controls", "layout": layout,
           "language_revision": "ef52a4ccac4463223e30ddf43c72fa12e3538d58", "sample_rate_hz": 48000,
           "numerical_policy": "strict-f32-ftz-daz-0x9fc0", "llvm_opt": 3, "rounds": 2,
           "pairs_per_round": 32, "warmup_pairs_per_round": 16, "events_per_callback": 0,
           "thread_priority": "unchanged", "power_policy": "unchanged", "run_elapsed_seconds": 1,
           "compiler": "synthetic", "rustc_version": "synthetic", "clang_version": "synthetic", "os": "windows",
           "arch": "x86_64", "processor_identifier": "synthetic",
           "qpc_frequency_hz": 10000000,
           "affinity": {"active_processor_groups": 1, "selected_group": 0, "selected_processor": 0,
                        "policy": "pinned benchmark thread only", "selected_thread_mask": hx(1), "process_mask": hx(255), "system_mask": hx(255),
                        "original_thread_mask": hx(255), "restored_thread_mask_readback": hx(255),
                        "restore_status": "restored and checked"},
           "empty_clock_ticks": [1] * 1024, "empty_clock_ticks_summary": stats([1] * 1024),
           "empty_clock_samples": [{"start_tick": 10000 + 2 * index, "end_tick": 10001 + 2 * index,
                                    "batch_ticks": 1, "start_cpu": 0, "end_cpu": 0} for index in range(1024)],
           "construction_order": [], "case_count": 15, "verified_output_frames_total": 0,
           "timed_source_frames_total": 471449600, "warmup_source_frames_total": 235724800, "cases": []}
    for case_index, (workload, mode, frames, calls) in enumerate(
            (w, m, f, c) for w in WORKLOADS for m, f, c in SHAPES):
        data = input_bytes(frames, workload != "decay")
        input_path = folder / f"{workload}-{frames}-input.bin"
        input_path.write_bytes(data)
        slice_input = 0x30000000 + case_index * 0x100000 if workload != "decay" else 4
        actual_input = slice_input if workload != "decay" else 0
        output = 0x40000000 + case_index * 0x100000
        horizon = frames * calls
        modules = modules_by_workload[workload]
        case = {"case_id": f"{workload}-{mode}-{frames}", "workload": workload, "kernel": mode,
                "frames": frames, "callbacks_per_batch": calls, "horizon_frames": horizon,
                "has_input": workload != "decay", "source_path": str(folder / f"{workload}.aud"),
                "source_fnv1a64": "0000000000000001", "plan_descriptor_path": str(folder / f"{workload}-descriptor.bin"),
                "plan_descriptor_fnv1a64": "0000000000000002", "input_path": str(input_path), "input_fnv1a64": fnv1a64(data),
                "input_pointer": hx(actual_input), "input_slice_pointer": hx(slice_input), "output_pointer": hx(output),
                "input_alignment": align(actual_input), "output_alignment": align(output),
                "verified_output_frames_per_path": horizon, "preflight_paths": 12,
                "preflight_modes": ["tick", "block"], "preflight_context_slots": [0, 1],
                "all_horizon_outputs_states_finite": True, "decay_all_horizon_values_normal": True if workload == "decay" else None,
                "expected_final_state_bits": ["0x3f000000"] * modules[0]["state_words"],
                "expected_last_output_fnv1a64": "0000000000000003", "reference_output_path": str(folder / "reference-output.bin"),
                "reference_states_path": str(folder / "reference-states.bin"), "backend_modules": modules, "comparisons": []}
        for comparison_index, (name, backends) in enumerate(zip(COMPARISONS, ARMS)):
            a_ticks, b_ticks = ((10000, 9800 if failing_case == case_index else 5000), (10000, 7500),
                                (10000, 10000), (5000, 5000), (7500, 7500))[comparison_index]
            samples = []
            for r in range(2):
                for p in range(32):
                    first = "a" if (r + p) % 2 == 0 else "b"
                    order = comparison_index if r == 0 else 4 - comparison_index
                    sequence = case_index * 320 + r * 160 + order * 32 + p
                    sample = {"sequence": sequence, "round": r, "pair": p, "first": first, "comparison_order_index": order}
                    counter = 10000000 + sequence * 100000
                    for arm_name in (first, "b" if first == "a" else "a"):
                        arm_index = 0 if arm_name == "a" else 1
                        backend = backends[arm_index]
                        module = next(module for module in modules if module["backend"] == backend)
                        slot = r if arm_name == "a" else 1 - r
                        ticks = a_ticks if arm_name == "a" else b_ticks
                        export = "process" if mode == "block" else "tick"
                        arm = {"backend": backend, "context_slot": slot, **{field: module[field] for field in
                               ("module_base", "tick_pointer", "process_pointer", "query_pointer")},
                               **{field: module["contexts"][slot][field] for field in ("context_pointer", "parameters_pointer")},
                               "entry_pointer": module[f"{export}_pointer"], "entry_rva": module[f"{export}_rva"],
                               **{field: case[field] for field in ("input_pointer", "input_slice_pointer", "output_pointer")},
                               "start_tick": counter, "end_tick": counter + ticks, "batch_ticks": ticks,
                               "start_cpu": 0, "end_cpu": 0}
                        sample[arm_name] = arm
                        counter += ticks + 1
                    samples.append(sample)
            case["comparisons"].append({"name": name, "arm_a": backends[0], "arm_b": backends[1],
                "a_batch_ticks": stats([a_ticks] * 64), "b_batch_ticks": stats([b_ticks] * 64),
                "a_batch_average_callback_ns": stats([a_ticks * 1e9 / 10000000 / calls] * 64),
                "b_batch_average_callback_ns": stats([b_ticks * 1e9 / 10000000 / calls] * 64),
                "paired_b_over_a": stats([Fraction(b_ticks, a_ticks)] * 64),
                "zero_a_batch_count": 0, "zero_b_batch_count": 0, "endpoint_cpu_changes": 0, "samples": samples})
        raw["verified_output_frames_total"] += horizon * 12
        raw["cases"].append(case)
    construction = [(w, b, s) for w in WORKLOADS for b in ("native", "native-allocated", "llvm") for s in (0, 1)]
    if layout == "reverse":
        construction.reverse()
    for index, (workload, backend, slot) in enumerate(construction):
        module = next(module for module in modules_by_workload[workload] if module["backend"] == backend)
        raw["construction_order"].append({"construction_index": index, "workload": workload, "backend": backend, "slot": slot,
            **{field: module[field] for field in ("dll", "module_base", "tick_pointer", "process_pointer", "query_pointer")},
            **{field: module["contexts"][slot][field] for field in ("context_pointer", "parameters_pointer")}})
    return raw


def self_test():
    rules = validate_declaration(json.loads(DECLARATION.read_text(encoding="utf-8")))
    arithmetic_self_tests(rules)
    with TemporaryDirectory(prefix="c006-analyzer-controls-") as temporary:
        folder = Path(temporary)
        forward = synthetic_run("forward", folder)
        reverse = synthetic_run("reverse", folder)
        parsed = [checked_run(raw, rules) for raw in (forward, reverse, forward)]
        positive = combine_runs(parsed, rules)
        require(all(case[target]["classification"] == "conditional_repeatable_batch_average_cost_advantage"
                    for case in positive["cases"] for target in ("native_allocated", "llvm_o3")), "Positive complete protocol fixture failed")
        rejected = checked_run(synthetic_run("reverse", folder, failing_case=0), rules)
        negative = combine_runs([parsed[0], rejected, parsed[2]], rules)
        require(negative["cases"][0]["native_allocated"]["classification"] == "not_established_across_all_three_runs" and
                negative["cases"][0]["llvm_o3"]["classification"] == "conditional_repeatable_batch_average_cost_advantage",
                "Failed repeat was pooled away or contaminated independent LLVM comparison")
        for fault in ("missing_case", "duplicate_case", "wrong_parity", "slot", "entry", "interval", "cpu", "construction", "summary", "input_hash"):
            broken = deepcopy(forward)
            sample = broken["cases"][0]["comparisons"][0]["samples"][0]
            if fault == "missing_case":
                broken["cases"].pop()
            elif fault == "duplicate_case":
                broken["cases"][1] = deepcopy(broken["cases"][0])
            elif fault == "wrong_parity":
                sample["first"] = "b"
            elif fault == "slot":
                sample["a"]["context_slot"] = 1
            elif fault == "entry":
                sample["a"]["entry_pointer"] = sample["a"]["tick_pointer"]
            elif fault == "interval":
                sample["a"]["end_tick"] += 1
            elif fault == "cpu":
                sample["a"]["end_cpu"] = 1
            elif fault == "construction":
                broken["construction_order"].reverse()
            elif fault == "summary":
                broken["cases"][0]["comparisons"][0]["a_batch_ticks"]["median"] += 1
            else:
                broken["cases"][0]["input_fnv1a64"] = "0000000000000000"
            try:
                checked_run(broken, rules)
            except ProtocolError:
                continue
            raise ProtocolError(f"Constructed full-protocol {fault} fault was accepted")
        path = folder / "gain-127-input.bin"
        saved = path.read_bytes()
        path.write_bytes(saved[:-1])
        try:
            checked_run(forward, rules)
        except ProtocolError:
            pass
        else:
            raise ProtocolError("Changed persisted input bytes were accepted")
        path.write_bytes(saved)
    print("PASS: exact ratio/threshold boundaries; clock-floor and zero rejection; reversal, hard-control and margin rejection; complete 15-case protocol positive and mutation controls; input-byte binding; independent three-run acceptance/rejection")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("paths", nargs="*", type=Path)
    parser.add_argument("--self-test", action="store_true")
    arguments = parser.parse_args()
    try:
        if arguments.self_test:
            require(not arguments.paths, "Self-test does not take timing result paths")
            self_test()
        else:
            require(len(arguments.paths) in (1, 3), "Supply one raw path or the three declared ordered raw paths")
            result = analyze(arguments.paths[0]) if len(arguments.paths) == 1 else analyze_runs(arguments.paths)
            print(json.dumps(result, indent=2))
    except (ProtocolError, OSError, json.JSONDecodeError) as error:
        parser.exit(1, f"C006 analysis rejected: {error}\n")
