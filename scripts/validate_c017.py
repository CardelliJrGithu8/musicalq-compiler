"""Read-only C017 source, retained-byte and measurement validator."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess

from record_c017 import ROOT, OUT, STATUS, COMMON, PREVIOUS, PREVIOUS_SHA, digest, hashes, check_hashes, source_paths, historical_paths, normalized_object, classify


def main():
    parser = argparse.ArgumentParser()
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--historical", action="store_true")
    group.add_argument("--check-git-head", action="store_true")
    parser.add_argument("--require-independent-review", action="store_true")
    args = parser.parse_args()
    path = OUT/"validation.json"; record = json.loads(path.read_text(encoding="utf-8"))
    assert record["status"] == STATUS and record["release_tests_total"] == 106
    assert sum(record["release_test_group_counts"]) == 106
    check_hashes(record["artifact_hashes"]); check_hashes(record["historical_evidence_hashes"])
    check_hashes(record["executables"])
    assert hashes(historical_paths()) == record["historical_evidence_hashes"]
    assert set(record["source_archive"]) == set(record["source_hashes"])
    for name,item in record["source_archive"].items():
        assert digest(ROOT/item["path"]) == item["sha256"] == record["source_hashes"][name]
    research = ROOT/record["source_archive"]["docs/development/C017/research-sources.json"]["path"]
    assert json.loads(research.read_text(encoding="utf-8")) == record["research_sources"]
    check_hashes({f["path"]:f["sha256"] for f in record["research_sources"]["files"]})
    check_hashes({b["path"]:b["sha256"] for b in record["legacy_generated_byte_bindings"]})
    assert len(record["legacy_generated_byte_bindings"]) == 893
    previous = record["predecessor"]
    assert ROOT/previous["path"] == PREVIOUS and previous["sha256"] == PREVIOUS_SHA
    assert digest(ROOT/previous["path"]) == previous["sha256"]
    old = json.loads((ROOT/previous["path"]).read_text(encoding="utf-8"))
    old_prefix = old["test_artifact_root"]+"/"
    inherited = {name:value for name,value in old["artifact_hashes"].items()
        if name.startswith(old_prefix) and Path(name).suffix in [".bin",".dll"]}
    assert len({b["previous_path"] for b in record["legacy_generated_byte_bindings"]}) == 893
    assert {b["previous_path"]:b["sha256"] for b in record["legacy_generated_byte_bindings"]} == inherited
    for binding in record["legacy_generated_byte_bindings"]:
        assert old["artifact_hashes"][binding["previous_path"]] == binding["sha256"]
        assert binding["path"] == record["test_artifact_root"]+"/"+binding["previous_path"].removeprefix(old_prefix)
    for command in record["commands"]:
        assert command["exit_code"] == 0 and digest(ROOT/command["log"]) == command["sha256"]
    assert record["affinity"]["applied_mask"] == 4
    assert record["affinity"]["original_mask"] == record["affinity"]["restored_mask"]
    assert record["frontend_revision"] == "63963bbcaf10b6cf01e1df1909239981d4a192a1"
    rows = record["timing_invocations"]
    assert len(rows) == 168 and sum(r["measured"] for r in rows) == 144
    assert classify(rows) == record["classifications"]
    root = ROOT/record["test_artifact_root"]; art = root.parent
    actual_artifacts = hashes(p for p in art.parent.rglob("*") if p.is_file() and p.relative_to(art.parent).parts[0] != "delivery")
    assert actual_artifacts == record["artifact_hashes"]
    freeze = json.loads((ROOT/record["attempt"]/"pre-execution-hashes.json").read_text(encoding="utf-8"))
    assert freeze == record["source_hashes"]
    assert "C017_SOURCE_PROTOCOL_ACCEPTED" in (ROOT/record["attempt"]/"pre-execution-review.md").read_text(encoding="utf-8")
    for case in ["short","poly8","poly16"]:
        inputs = art/"inputs"/case
        a,b = [(inputs/f"{label}.ll").read_text(encoding="utf-8") for label in ["off","on"]]
        assert b.count(" noimplicitfloat") == 1 and b.replace(" noimplicitfloat", "") == a
        case_rows = [r for r in rows if r["case"] == case]
        assert len(case_rows) == 56
        for row in case_rows:
            assert row["exit_code"] == 0 and row["affinity_mask"] == 4
            assert row["end_ns"]-row["start_ns"] == row["duration_ns"] > 0
            assert digest(inputs/("on.ll" if row["policy"] else "off.ll")) == row["input_sha256"]
            assert digest(ROOT/row["log"]) == row["log_sha256"]
            assert digest(ROOT/row["output"]) == row["output_sha256"]
            if row["stage"] == "object":
                assert sha256(normalized_object(ROOT/row["output"])).hexdigest() == row["normalized_coff_sha256"]
        assert len({r["normalized_coff_sha256"] for r in case_rows if r["stage"] == "object"}) == 1
        for stage in ["object","optimized-ir"]:
            stage_rows = [r for r in case_rows if r["stage"] == stage]
            assert len({tuple(r["argv"]) for r in stage_rows}) == 1
            destination = art/"timing"/case
            expected_argv = [next(n for n in record["tool_hashes"] if Path(n).name == "clang.exe")]+COMMON+(
                ["-c"] if stage == "object" else ["-S","-emit-llvm"])+[str(destination/"current.ll"),"-o",
                str(destination/("current.obj" if stage == "object" else "current.optimized.ll"))]
            assert stage_rows[0]["argv"] == expected_argv
            for stratum in [0,1]:
                warm = [r for r in stage_rows if r["stratum"] == stratum and r["kind"] == "warmup"]
                assert [r["policy"] for r in warm] == ([False,True] if stratum == 0 else [True,False])
                for n in range(3):
                    pair = [r for r in stage_rows if r["stratum"] == stratum and r["round"] == n and r["kind"] == "AB"]
                    forward = (n%2 == 0) == (stratum == 0)
                    assert [r["policy"] for r in pair] == ([False,True] if forward else [True,False])
                    aa = [r for r in stage_rows if r["stratum"] == stratum and r["round"] == n and r["kind"] == "AA"]
                    assert [r["policy"] for r in aa] == [False,False]
                    assert [r["position"] for r in aa] == [0,1] and [r["position"] for r in pair] == [0,1]
    frozen_poly = ROOT/record["source_archive"]["docs/development/C013/poly.aud"]["path"]
    poly = frozen_poly.read_bytes()
    assert (art/"inputs/poly8/source.aud").read_bytes() == poly
    assert (art/"inputs/poly16/source.aud").read_bytes() == poly.replace(b"voices v: Voice[8];", b"voices v: Voice[16];")
    short_source = ROOT/record["source_archive"]["docs/development/C014/held-out.aud"]["path"]
    assert (art/"inputs/short/source.aud").read_bytes() == short_source.read_bytes()
    from record_c014 import descriptor_constants
    for case, expected in [("poly8",2049),("poly16",4097),("short",None)]:
        directory = art/"inputs"/case
        _,identity = descriptor_constants(directory/"descriptor.bin")
        shape = json.loads((directory/"shape.json").read_text(encoding="utf-8"))
        assert shape["values"] == identity["values"] and shape["states"] == identity["state_words"]
        assert shape["parameters"] == identity["parameter_words"] and shape["literal_policy"] == "legacy"
        if expected is not None: assert shape["values"] == expected
    assert [p["policy"] for p in record["isolated_tick_profiles"]] == ["off","on"]
    for profile in record["isolated_tick_profiles"]:
        assert digest(ROOT/profile["object"]) == profile["sha256"]
        assert sha256(normalized_object(ROOT/profile["object"])).hexdigest() == profile["normalized_coff_sha256"]
        label = profile["policy"]
        assert digest(art/"inputs/poly16"/f"tick-{label}.ll") == profile["input_sha256"]
        full = (art/"inputs/poly16"/f"{label}.ll").read_text(encoding="utf-8")
        start = full.index("define float @mq_tick_v1"); end = full.index("\n}\n", start)+3
        assert (art/"inputs/poly16"/f"tick-{label}.ll").read_text(encoding="utf-8") == full[:end]
        assert profile["affinity_mask"] == 4
        expected = [next(n for n in record["tool_hashes"] if Path(n).name == "clang.exe")]+COMMON+["-ftime-report","-c",
            str(art/"profiles/current.ll"),"-o",str(art/"profiles/current.obj")]
        assert profile["argv"] == expected
        assert sum(c["argv"] == expected for c in record["commands"]) == 2
    assert len({p["normalized_coff_sha256"] for p in record["isolated_tick_profiles"]}) == 1
    for case in ["short","select"]:
        directory = root/"llvm-tick-policy"/case
        for opt in [0,3]:
            off,on = [directory/f"{label}-O{opt}/llvm.obj" for label in ["off","on"]]
            assert normalized_object(off) == normalized_object(on)
            assert off.with_suffix(".dll").read_bytes() == on.with_suffix(".dll").read_bytes()
    runtime = root/"llvm-tick-policy"
    paths = [runtime/case/f"{label}-O{opt}/llvm.dll" for case in ["short","select"] for opt in [0,3] for label in ["off","on"]]
    paths += [runtime/"cli-short/llvm.dll",runtime/"cli-render/llvm.dll"]
    assert set(paths) == set(runtime.rglob("*.dll")) and len(paths) == 10
    assert {p.with_suffix(".obj") for p in paths} == set(runtime.rglob("*.obj"))
    for extension in ["dll","ll","descriptor.bin","metadata.json"]:
        assert (runtime/"cli-short/llvm.dll").with_suffix("."+extension).read_bytes() == (runtime/"short/on-O3/llvm.dll").with_suffix("."+extension).read_bytes()
    cli = json.loads((runtime/"cli-short/cli-command.json").read_text(encoding="utf-8"))
    render = json.loads((runtime/"cli-render/cli-command.json").read_text(encoding="utf-8"))
    assert cli["exit_code"] == render["exit_code"] == 0
    assert cli["command"][1] == "build" and render["command"][1] == "render"
    for command in [cli["command"],render["command"]]:
        assert command[command.index("--llvm-tick-noimplicitfloat")+1] == "on"
    assert render["command"][render["command"].index("--llvm-literals")+1] == "interned"
    assert render["command"][render["command"].index("--kernel")+1] == "tick"
    wav = (runtime/"cli-render/llvm.wav").read_bytes()
    assert len(wav) == 44+48*4 and wav[44:] == (0x3e800000).to_bytes(4,"little")*48
    for name in ["native","allocated","public","check","inspect","invalid-value","missing-value"]:
        rejection = json.loads((runtime/"cli-short"/f"rejected-{name}.json").read_text(encoding="utf-8"))
        assert rejection["exit_code"] != 0
        assert not (runtime/f"cli-rejected-{name}").exists()
    if not args.historical:
        check_hashes(record["source_hashes"])
        snapshot = ROOT/record["attempt"] / "pre-execution-review.md"
        assert hashes(source_paths()+[snapshot]) == record["source_hashes"]
        for name,value in record["tool_hashes"].items(): assert digest(Path(name)) == value
    if args.require_independent_review:
        review = ROOT/"docs/development/C017/INDEPENDENT_REVIEW.md"
        assert "C017_INDEPENDENT_RETAINED_DATA_REVIEW_PASS" in review.read_text(encoding="utf-8")
        receipt = json.loads((OUT/"independent-review.json").read_text(encoding="utf-8"))
        assert receipt["validation_sha256"] == digest(path)
        assert receipt["status"] == "PASS"
    if args.check_git_head:
        checked = dict(record["source_hashes"])
        for file in (ROOT/"docs/development/C017").rglob("*"):
            if file.is_file() and file.suffix != ".pyc" and "__pycache__" not in file.parts:
                checked[file.relative_to(ROOT).as_posix()] = digest(file)
        for name,value in checked.items():
            actual = subprocess.check_output(["git","show",f"HEAD:{name}"],cwd=ROOT)
            assert sha256(actual).hexdigest() == value, name
    print(json.dumps({"status":"PASS","tests":106,"legacy_equal":893,"source_files":len(record["source_hashes"]),
        "artifact_files":len(record["artifact_hashes"]),"timing_calls":168,"independent_review_required":args.require_independent_review,
        "current_sources_match_git_head":args.check_git_head,"historical":args.historical,
        "admitted_cells":[f"{r['case']}/{r['stage']}" for r in record["classifications"] if r["admitted_benefit"]]},indent=2))


if __name__ == "__main__": main()
