import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
from statistics import median

ROOT = Path(__file__).resolve().parents[1]
DECLARATION = ROOT / "docs/development/C004/declaration.json"


def percentile(values, percent):
    ordered = sorted(values)
    assert ordered
    return ordered[(len(ordered) * percent + 99) // 100 - 1]


def strata(samples, rounds=3, pairs=64):
    assert len(samples) == rounds * pairs
    seen = set()
    grouped = {(round_index, first): [] for round_index in range(rounds) for first in ["a", "b"]}
    for sample in samples:
        round_index, pair, first = sample["round"], sample["pair"], sample["first"]
        assert type(round_index) is int and 0 <= round_index < rounds
        assert type(pair) is int and 0 <= pair < pairs
        assert (round_index, pair) not in seen
        seen.add((round_index, pair))
        assert first == ("a" if (round_index + pair) % 2 == 0 else "b")
        assert type(sample["a_ticks"]) is int and sample["a_ticks"] >= 0
        assert type(sample["b_ticks"]) is int and sample["b_ticks"] >= 0
        grouped[(round_index, first)].append(sample)
    assert all(len(values) == pairs // 2 for values in grouped.values())
    return grouped


def comparison(samples, frequency, calls, minimum_ticks, rounds=3, pairs=64):
    assert frequency > 0 and calls > 0
    groups = strata(samples, rounds, pairs)
    details = []
    for (round_index, first), values in groups.items():
        a = [value["a_ticks"] for value in values]
        b = [value["b_ticks"] for value in values]
        ratios = [value["b_ticks"] / value["a_ticks"] for value in values if value["a_ticks"] > 0]
        details.append({"round": round_index, "first": first, "pairs": len(values),
                        "a_median_ticks": median(a), "b_median_ticks": median(b),
                        "paired_b_over_a_median": median(ratios) if ratios else None})
    zero_count = sum(value["a_ticks"] == 0 for value in samples) + sum(value["b_ticks"] == 0 for value in samples)
    resolved = zero_count == 0 and all(value[arm] >= minimum_ticks for value in details
                                      for arm in ["a_median_ticks", "b_median_ticks"])
    scale = 1e9 / frequency / calls
    a = [value["a_ticks"] for value in samples]
    b = [value["b_ticks"] for value in samples]
    return {"clock_resolved": resolved, "zero_batch_intervals": zero_count, "strata": details,
            "a_median_average_callback_ns": median(a) * scale,
            "b_median_average_callback_ns": median(b) * scale,
            "a_p99_batch_ticks": percentile(a, 99), "b_p99_batch_ticks": percentile(b, 99),
            "scope": "Medians of per-batch average callback costs; p99 fields are whole-batch intervals, not individual callback tails."}


def classify(candidate, controls, minimum_ticks, frequency, calls, declaration):
    analyzed = [comparison(samples, frequency, calls, minimum_ticks,
                           declaration["rounds"], declaration["pairs_per_round"])
                for samples in [candidate, *controls]]
    resolved = all(value["clock_resolved"] for value in analyzed)
    control_ratios = [value["paired_b_over_a_median"] for control in analyzed[1:] for value in control["strata"]]
    bias = max((abs(value - 1) for value in control_ratios if value is not None), default=None)
    ceiling = min(declaration["meaningful_ratio_ceiling"], 1 - declaration["control_bias_multiplier"] * bias) if bias is not None else None
    ratios = [value["paired_b_over_a_median"] for value in analyzed[0]["strata"]]
    if not resolved:
        status = "unresolved_clock"
    elif any(value is None or value >= 1 for value in ratios):
        status = "not_established_order_or_round_reversal"
    elif ceiling is None or not all(value < ceiling for value in ratios):
        status = "not_established_declared_margin"
    else:
        status = "conditional_mean_cost_advantage"
    return {"classification": status, "all_comparisons_clock_resolved": resolved,
            "largest_control_stratum_absolute_ratio_bias": bias,
            "strict_ratio_ceiling_from_declaration": ceiling,
            "tick_block": analyzed[0], "tick_tick_control": analyzed[1], "block_block_control": analyzed[2]}


def self_test():
    declaration = json.loads(DECLARATION.read_text(encoding="utf-8"))
    samples = lambda a, b: [{"round": r, "pair": p, "first": "a" if (r + p) % 2 == 0 else "b",
                             "a_ticks": a, "b_ticks": b} for r in range(3) for p in range(64)]
    controls = [samples(10000, 10000), samples(5000, 5000)]
    classify_one = lambda candidate, aa=controls: classify(candidate, aa, 32, 10000000, 256, declaration)
    assert classify_one(samples(10000, 5000))["classification"] == "conditional_mean_cost_advantage"
    assert classify_one(samples(16, 8))["classification"] == "unresolved_clock"
    zero = samples(10000, 5000)
    zero[0]["b_ticks"] = 0
    assert classify_one(zero)["classification"] == "unresolved_clock"
    reversal = samples(10000, 5000)
    for value in reversal:
        if value["first"] == "b":
            value["b_ticks"] = 11000
    assert classify_one(reversal)["classification"] == "not_established_order_or_round_reversal"
    biased_controls = [samples(10000, 11000), samples(5000, 5000)]
    assert classify_one(samples(10000, 9000), biased_controls)["classification"] == "not_established_declared_margin"
    broken = samples(10000, 5000)
    broken[0]["first"] = "b"
    try:
        classify_one(broken)
        raise RuntimeError("Incorrect pair ordering passed protocol verification")
    except AssertionError:
        pass
    assert percentile([1, 2, 3, 4], 95) == 4
    print("PASS: independent classifier positive control, clock-floor/zero/order/A-A negative controls, protocol rejection and nearest-rank arithmetic")


def analyze(path):
    raw = json.loads(path.read_text(encoding="utf-8"))
    declaration = json.loads(DECLARATION.read_text(encoding="utf-8"))
    assert raw["schema"] == 1 and raw["sample_rate_hz"] == 48000 and raw["events_per_callback"] == 0
    assert raw["method_revision"] == declaration["revision"]
    assert raw["numerical_policy"] == "strict-f32-ftz-daz-0x9fc0"
    assert raw["language_revision"] == "ef52a4ccac4463223e30ddf43c72fa12e3538d58"
    for key in ["pairs_per_round", "rounds", "warmup_pairs_per_round"]:
        assert raw[key] == declaration[key]
    frequency = raw["qpc_frequency_hz"]
    assert type(frequency) is int and frequency > 0
    clock = raw["empty_clock_ticks"]
    assert len(clock) == declaration["empty_clock_samples"]
    assert all(type(value) is int and value >= 0 for value in clock)
    floor = max(declaration["minimum_stratum_median_ticks"],
                declaration["minimum_stratum_median_over_empty_p95"] * max(1, percentile(clock, 95)))
    affinity = raw["affinity"]
    assert affinity["active_processor_groups"] == 1
    pinned = affinity["selected_processor"] is not None
    assert affinity["policy"] == ("pinned benchmark thread only" if pinned else "ambient; no thread affinity change")
    if pinned:
        assert affinity["selected_group"] == 0 and affinity["restore_status"] == "restored and checked"
        assert affinity["original_thread_mask"] == affinity["restored_thread_mask_readback"]
        assert int(affinity["selected_thread_mask"], 16) == 1 << affinity["selected_processor"]
        assert int(affinity["selected_thread_mask"], 16) & ~int(affinity["process_mask"], 16) == 0
    else:
        assert affinity["restore_status"] == "unchanged"
    full = raw["scope"] == "full"
    assert full or raw["scope"] == "native-order"
    wanted = {(workload, backend, frames) for workload in (["gain", "decay", "recurrence"] if full else ["decay", "recurrence"])
              for backend in (["native", "llvm"] if full else ["native"])
              for frames in (declaration["frames"] if full else [4096])}
    assert raw["case_count"] == len(raw["cases"]) == len(wanted)
    seen = set()
    cases = []
    total_batches = total_callbacks = total_frames = preflight_frames = 0
    all_cpus = set()
    for case in raw["cases"]:
        key = (case["workload"], case["backend"], case["frames"])
        assert key in wanted and key not in seen
        seen.add(key)
        calls = dict(zip(declaration["frames"], declaration["batch_calls"]))[case["frames"]]
        assert case["callbacks_per_batch"] == calls
        assert case["horizon_frames"] == case["verified_output_frames_per_arm"] == case["frames"] * calls
        assert case["llvm_opt"] == 3
        if case["workload"] == "decay":
            assert case["decay_all_horizon_values_normal"] is True
            assert len(case["expected_final_state_bits"]) == 1
            bits = int(case["expected_final_state_bits"][0], 16)
            assert 0 < (bits & 0x7f800000) < 0x7f800000
        preflight_frames += case["verified_output_frames_per_arm"]
        names = [value["name"] for value in case["comparisons"]]
        assert names == ["tick-block", "tick-tick-control", "block-block-control"]
        normalized = []
        endpoint_changes = 0
        for record, modes in zip(case["comparisons"], [("tick", "block"), ("tick", "tick"), ("block", "block")]):
            assert (record["arm_a"], record["arm_b"]) == modes
            samples = []
            changes = 0
            for value in record["samples"]:
                sample = {key: value[key] for key in ["round", "pair", "first"]}
                for arm in ["a", "b"]:
                    measurement = value[arm]
                    assert all(type(measurement[field]) is int for field in ["start_tick", "end_tick", "batch_ticks"])
                    assert measurement["end_tick"] - measurement["start_tick"] == measurement["batch_ticks"]
                    sample[f"{arm}_ticks"] = measurement["batch_ticks"]
                    for point in ["start_cpu", "end_cpu"]:
                        cpu = measurement[point]
                        assert type(cpu) is int and 0 <= cpu < 64
                        all_cpus.add(cpu)
                        if pinned:
                            assert cpu == affinity["selected_processor"]
                    changes += measurement["start_cpu"] != measurement["end_cpu"]
                samples.append(sample)
            assert changes == record["endpoint_cpu_changes"]
            endpoint_changes += changes
            normalized.append(samples)
            strata(samples, declaration["rounds"], declaration["pairs_per_round"])
            for arm in ["a", "b"]:
                values = [sample[f"{arm}_ticks"] for sample in samples]
                assert record[f"zero_{arm}_batch_count"] == sum(value == 0 for value in values)
                reported = record[f"{arm}_batch_ticks"]
                assert reported["count"] == len(values)
                for field, expected in [("median", median(values)), ("p95", percentile(values, 95)),
                                        ("p99", percentile(values, 99)), ("max", max(values))]:
                    assert math.isclose(reported[field], expected, rel_tol=1e-12, abs_tol=1.1e-6)
                expected_average = median(values) * 1e9 / frequency / calls
                assert math.isclose(record[f"{arm}_batch_average_callback_ns"]["median"], expected_average,
                                    rel_tol=1e-12, abs_tol=1.1e-6)
            intervals = 2 * len(samples)
            total_batches += intervals
            total_callbacks += intervals * calls
            total_frames += intervals * calls * case["frames"]
        interpretation = classify(normalized[0], normalized[1:], floor, frequency, calls, declaration)
        cases.append({"workload": key[0], "backend": key[1], "frames": key[2], "callbacks_per_batch": calls,
                      "endpoint_cpu_changes": endpoint_changes, **interpretation})
    assert seen == wanted and raw["verified_output_frames_per_arm_total"] == preflight_frames
    return {"schema": 1, "status": "RAW_PROTOCOL_AND_ARITHMETIC_VERIFIED",
            "raw_sha256": sha256(path.read_bytes()).hexdigest(), "declaration_sha256": sha256(DECLARATION.read_bytes()).hexdigest(),
            "scope": raw["scope"], "affinity": affinity, "observed_cpu_endpoints": sorted(all_cpus),
            "qpc_frequency_hz": frequency, "empty_clock_p95_ticks": percentile(clock, 95),
            "required_stratum_median_ticks": floor, "measured_batch_intervals": total_batches,
            "measured_checked_callbacks": total_callbacks, "measured_source_frames": total_frames,
            "preflight_output_frames_per_arm": preflight_frames,
            "cases": cases, "interpretation": "Conditional within-run average-cost classification under frozen rules. No confidence interval, individual tail bound, affinity-only causality or cross-backend ranking."}


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("path", nargs="?", type=Path)
    parser.add_argument("--self-test", action="store_true")
    arguments = parser.parse_args()
    if arguments.self_test:
        self_test()
    else:
        assert arguments.path is not None
        output = analyze(arguments.path)
        print(json.dumps(output, indent=2))
