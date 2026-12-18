"""Independent C021 retained-data reader. No producing imports or tool execution."""
from collections import Counter
import hashlib
import json
from pathlib import Path
import re
import struct

ROOT = Path(__file__).resolve().parents[4]
OUT = ROOT / "docs/development/C021/evidence"
PREVIOUS_PATH = "docs/development/C020/evidence/validation.json"
PREVIOUS_SHA = "305773156c7b971d7cece96dae44042a4b92f4cde1bf639994118222b40d6418"
REVISION = "63963bbcaf10b6cf01e1df1909239981d4a192a1"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def read(path):
    def unique(pairs):
        out = {}
        for key, value in pairs:
            assert key not in out, f"Duplicate JSON field: {key}"
            out[key] = value
        return out
    return json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique)


def retained(name):
    value = str(name)
    if value.startswith("\\\\?\\"):
        assert len(value) > 6 and value[4].isalpha() and value[5:7] == ":\\"
        value = value[4:]
    path = Path(value)
    if not path.is_absolute():
        path = ROOT / path
    path.resolve().relative_to(ROOT.resolve())
    return path


def relative(path):
    return path.resolve().relative_to(ROOT.resolve()).as_posix()


class Evidence:
    def __init__(self):
        self.identities = {}

    def bind(self, name, expected=None):
        path = retained(name)
        actual = digest(path)
        if expected is not None:
            assert actual == expected, f"Changed identity: {relative(path)}"
        key = relative(path)
        assert key not in self.identities or self.identities[key] == actual
        self.identities[key] = actual
        return path

    def mapping(self, mapping):
        for name, expected in mapping.items():
            self.bind(name, expected)


ARITHMETIC = {"Add": 6, "Sub": 7, "Mul": 8, "Div": 9}
COMPARISONS = {"Eq": 0, "Ne": 1, "Lt": 2, "Le": 3, "Gt": 4, "Ge": 5}
BOOLEAN = {"And": 18, "Or": 19, "Eq": 20, "Ne": 21}
INTEGER = {"Add": 25, "Sub": 26, "Mul": 27}
LEAVES = {"Constant", "IntConstant", "BoolConstant", "Input", "SampleRate", "Parameter", "State"}
UNARY = {"Neg", "Not", "IntNeg", "ToF32"}
BINARY = {"Binary", "Compare", "Boolean", "IntBinary", "IntCompare"}


def parse_plan(text):
    # Controlled Rust Debug dump grammar only; never eval or execute retained text.
    head = re.match(r"\Ascalar-tick-v([123]) (.*?) input=(true|false) context_words=(\d+) fp_mode=0x9fc0\n", text, re.S)
    assert head, "Invalid Plan header"
    version, processor, has_input, context = head.groups()
    version, context, has_input = int(version), int(context), has_input == "true"
    body = text[head.end():]
    state_types = None
    if version == 3:
        line, body = body.split("\n", 1)
        match = re.fullmatch(r"state_types \[(.*?)\]", line)
        assert match
        state_types = match[1].split(", ") if match[1] else []
        assert all(value in ["F32", "I32", "Bool"] for value in state_types)
    nodes = []
    spans = []
    tail = None
    for line in body.splitlines():
        match = re.fullmatch(r"v(\d+) = ([A-Za-z][A-Za-z0-9]*)(?:\((.*?)\))? @ (\d+)\.\.(\d+)", line)
        if match:
            index, kind, args, start, end = match.groups()
            assert int(index) == len(nodes) and tail is None
            assert kind in LEAVES | UNARY | BINARY | {"Select"}
            tokens = args.split(", ") if args is not None else []
            if kind in ["Input", "SampleRate"]:
                assert not tokens
            elif kind == "BoolConstant":
                assert tokens in [["true"], ["false"]]
                tokens = [tokens[0] == "true"]
            elif kind in BINARY:
                assert len(tokens) == 3
                table = {"Binary": ARITHMETIC, "Compare": COMPARISONS, "Boolean": BOOLEAN,
                         "IntBinary": INTEGER, "IntCompare": COMPARISONS}[kind]
                assert tokens[0] in table
                tokens = [tokens[0], int(tokens[1]), int(tokens[2])]
            else:
                assert len(tokens) == (3 if kind == "Select" else 1)
                assert all(re.fullmatch(r"-?\d+", token) for token in tokens)
                tokens = [int(token) for token in tokens]
            nodes.append((kind, tokens))
            spans.append([int(start), int(end)])
        else:
            assert tail is None
            tail = re.fullmatch(r"output v(\d+); commits \[(.*?)\]", line)
            assert tail, f"Invalid Plan line: {line!r}"
    assert tail and nodes and len(nodes) <= 16384
    output = int(tail[1]); assert output < len(nodes)
    commits = [(int(a), int(b)) for a, b in re.findall(r"\((\d+), (\d+)\)", tail[2])]
    assert tail[2] == ", ".join(f"({a}, {b})" for a, b in commits)
    state_count = context - len(nodes) - 2
    assert 0 <= state_count <= 1024
    if state_types:
        assert len(state_types) == state_count
    else:
        state_types = ["F32"] * state_count
    return {"version": version, "processor": processor, "input": has_input, "context": context,
            "nodes": nodes, "spans": spans, "output": output, "commits": commits,
            "state_types": state_types, "state_count": state_count}


def operands(node):
    kind, args = node
    if kind in UNARY:
        return args
    if kind in BINARY:
        return args[1:]
    if kind == "Select":
        return args
    return []


def instruction_words(node, version):
    kind, args = node
    if kind == "Constant":
        row = [0, args[0], 0, 0]
    elif kind == "IntConstant":
        row = [23, args[0] & 0xffffffff, 0, 0]
    elif kind == "BoolConstant":
        row = [10, int(args[0]), 0, 0]
    elif kind in ["Input", "SampleRate"]:
        row = [1 if kind == "Input" else 2, 0, 0, 0]
    elif kind in ["Parameter", "State"]:
        row = [3 if kind == "Parameter" else 4, args[0], 0, 0]
    elif kind in UNARY:
        row = [{"Neg": 5, "Not": 17, "IntNeg": 24, "ToF32": 34}[kind], args[0], 0, 0]
    elif kind == "Select":
        row = [22, *args]
    else:
        op, a, b = args
        tag = {"Binary": lambda: ARITHMETIC[op], "Compare": lambda: 11 + COMPARISONS[op],
               "Boolean": lambda: BOOLEAN[op], "IntBinary": lambda: INTEGER[op],
               "IntCompare": lambda: 28 + COMPARISONS[op]}[kind]()
        row = [tag, a, b, 0]
    return row[:3] if version == 1 else row


def descriptor_check(data, plan):
    assert len(data) >= 92 and len(data) % 4 == 0
    words = list(struct.unpack("<" + "I" * (len(data) // 4), data))
    header, identity = words[:16], words[16:]
    version, has_input, count, states, parameters, write_count, output = identity[:7]
    assert [version, has_input, count, states, write_count, output] == [plan["version"], int(plan["input"]),
        len(plan["nodes"]), plan["state_count"], len(plan["commits"]), plan["output"]]
    assert 0 <= parameters <= 1024
    assert header == [0x3143514d, len(data), 1, 0, plan["context"], states, parameters,
                      4096, 1024, 0x9fc0, has_input, 1, 1, len(identity) * 4, 0, 0]
    expected = identity[:7]
    for node in plan["nodes"]:
        expected.extend(instruction_words(node, version))
    if version == 3:
        expected.extend({"F32": 0, "I32": 1, "Bool": 2}[kind] for kind in plan["state_types"])
    prefix = len(expected)
    initial = identity[prefix:prefix + states + parameters]
    assert len(initial) == states + parameters
    assert all(kind != "Bool" or word in [0, 1] for kind, word in zip(plan["state_types"], initial))
    expected.extend(initial)
    for slot, value in plan["commits"]:
        expected.extend([slot, value])
    assert words[16:] == expected, "Descriptor does not encode the full raw Plan"
    plan["parameter_count"] = parameters
    return initial


def derived_report(plan):
    # A separate set-based reader over raw opcodes; no Rust analyzer is imported.
    rows = []
    for index, node in enumerate(plan["nodes"]):
        kind, args = node
        parents = operands(node)
        assert all(type(parent) is int and 0 <= parent < index for parent in parents)
        previous = [rows[parent] for parent in parents]
        if kind == "State":
            assert 0 <= args[0] < plan["state_count"]
            ty = {"F32": "f32", "I32": "i32", "Bool": "bool"}[plan["state_types"][args[0]]]
        elif kind in ["BoolConstant", "Compare", "Not", "Boolean", "IntCompare"]:
            ty = "bool"
        elif kind in ["IntConstant", "IntNeg", "IntBinary"]:
            ty = "i32"
        elif kind == "Select":
            assert previous[0]["type"] == "bool" and previous[1]["type"] == previous[2]["type"]
            ty = previous[1]["type"]
        else:
            ty = "f32"
        if kind == "Parameter":
            assert 0 <= args[0] < plan["parameter_count"]
        if kind == "Input":
            assert plan["input"]
        required = {"Neg": "f32", "Binary": "f32", "Compare": "f32", "Not": "bool", "Boolean": "bool",
                    "IntNeg": "i32", "IntBinary": "i32", "IntCompare": "i32", "ToF32": "i32"}.get(kind)
        if required:
            assert all(parent["type"] == required for parent in previous)
        params = {args[0]} if kind == "Parameter" else set()
        states = {args[0]} if kind == "State" else set()
        for parent in previous:
            params.update(parent["parameters"]); states.update(parent["states"])
        uses_input = kind == "Input" or any(parent["input"] for parent in previous)
        uses_rate = kind == "SampleRate" or any(parent["sample_rate"] for parent in previous)
        local_fp = kind in ["Binary", "Compare", "ToF32"]
        scope = "sample" if uses_input or states else "event-interval" if uses_rate or params else "static"
        rows.append({"value": index, "type": ty, "span": plan["spans"][index], "scope": scope,
                     "input": uses_input, "sample_rate": uses_rate, "parameters": sorted(params), "states": sorted(states),
                     "local_strict_fp": local_fp, "local_storage_read": kind in ["Parameter", "State"],
                     "strict_fp_dependency": local_fp or any(parent["strict_fp_dependency"] for parent in previous)})
    assert rows[plan["output"]]["type"] == "f32"
    slots = []
    for slot, value in plan["commits"]:
        assert slot not in slots and 0 <= slot < plan["state_count"] and 0 <= value < len(rows)
        assert rows[value]["type"] == {"F32": "f32", "I32": "i32", "Bool": "bool"}[plan["state_types"][slot]]
        slots.append(slot)
    return {"schema": 1, "analysis": "scalar-dependencies", "processor": plan["processor"],
            "language_revision": REVISION, "scheduling_permission": "none", "plan_modified": False,
            "written_states": sorted(slots), "scope_counts": {"static": sum(row["scope"] == "static" for row in rows),
             "event_interval": sum(row["scope"] == "event-interval" for row in rows),
             "sample": sum(row["scope"] == "sample" for row in rows)}, "values": rows}


def handwritten_check(report):
    # Manually specified facts from the predeclared 27-row table, independent of traversal.
    # Columns: type, input, rate, parameter ids, state ids, local FP, inherited FP, local storage.
    table = [
        ("f32",0,0,[],[],0,0,0), ("f32",0,1,[],[],0,0,0),
        ("f32",0,0,[0],[],0,0,1), ("f32",0,0,[1],[],0,0,1),
        ("f32",0,0,[],[0],0,0,1), ("i32",0,0,[],[1],0,0,1),
        ("bool",0,0,[],[2],0,0,1), ("f32",1,0,[],[],0,0,0),
        ("f32",0,1,[0],[],1,1,0), ("f32",0,1,[0],[],0,1,0),
        ("bool",0,0,[0,1],[],1,1,0), ("bool",0,0,[0,1],[],0,1,0),
        ("bool",0,0,[0,1],[2],0,1,0), ("f32",1,1,[0,1],[],0,1,0),
        ("bool",0,0,[],[],0,0,0), ("f32",0,0,[],[0],0,0,0),
        ("i32",0,0,[],[],0,0,0), ("i32",0,0,[],[],0,0,0),
        ("i32",0,0,[],[1],0,0,0), ("bool",0,0,[],[1],0,0,0),
        ("f32",0,0,[],[1],1,1,0), ("f32",0,1,[0],[1],0,1,0),
        ("f32",0,0,[0],[],1,1,0), ("f32",1,0,[],[],1,1,0),
        ("f32",0,0,[0,1],[],0,1,0), ("bool",0,0,[],[],0,0,0),
        ("i32",0,0,[],[],0,0,0),
    ]
    assert len(report["values"]) == len(table) == 27 and report["written_states"] == [0,1,2]
    for index, expected in enumerate(table):
        ty, uses_input, rate, params, states, local_fp, fp, storage = expected
        actual = report["values"][index]
        assert [actual[key] for key in ["type","input","sample_rate","parameters","states",
            "local_strict_fp","strict_fp_dependency","local_storage_read"]] == [ty,bool(uses_input),bool(rate),params,
                states,bool(local_fp),bool(fp),bool(storage)], f"Handwritten v{index}"
        scope = "sample" if uses_input or states else "event-interval" if rate or params else "static"
        assert actual["scope"] == scope and actual["span"] == [index*3,index*3+2]


def maximum_check(plan, report):
    assert len(report["values"]) == len(plan["nodes"]) == 16384
    assert plan["state_count"] == plan["parameter_count"] == 1024 and not plan["input"]
    assert report["written_states"] == []
    assert plan["output"] == 16383
    for index in range(13,16384):
        assert plan["nodes"][index] == ("Neg",[index-1])
        row = report["values"][index]
        assert row == {"value":index,"type":"f32","span":[index,index+1],"scope":"sample",
                       "input":False,"sample_rate":False,"parameters":[63,64,1023],"states":[63,64,1023],
                       "local_strict_fp":False,"local_storage_read":False,"strict_fp_dependency":True}
    for index, slot in [(0,63),(1,64),(2,1023),(11,63)]:
        assert report["values"][index]["parameters"] == [slot] and report["values"][index]["states"] == []
    for index, slot in [(3,63),(4,64),(5,1023)]:
        assert report["values"][index]["states"] == [slot] and report["values"][index]["parameters"] == []
    assert report["scope_counts"] == {"static":0,"event_interval":6,"sample":16378}


def review_analysis(record, evidence):
    base = retained(record["test_artifact_root"]) / "invariants"
    names = ["handwritten","slot-boundaries","conservative-states","source","raw-words"]
    assert {path.name for path in base.iterdir()} == set(names)
    summaries = {}
    bindings = []
    for name in names:
        directory = base / name
        plan = parse_plan(evidence.bind(directory / "plan.txt").read_text(encoding="utf-8"))
        initial = descriptor_check(evidence.bind(directory / "descriptor.bin").read_bytes(),plan)
        report = read(evidence.bind(directory / "analysis.json"))
        for row in report["values"]:
            assert type(row["value"]) is int
            assert all(type(row[key]) is bool for key in ["input","sample_rate","local_strict_fp","local_storage_read","strict_fp_dependency"])
            assert all(type(value) is int for key in ["parameters","states","span"] for value in row[key])
        assert report == derived_report(plan), f"Full independent report mismatch: {name}"
        if name == "handwritten":
            handwritten_check(report)
        elif name == "slot-boundaries":
            maximum_check(plan,report)
        elif name == "conservative-states":
            assert plan["state_count"] == 3 and plan["parameter_count"] == 0
            assert plan["commits"] == [(1,5),(0,0)] and report["written_states"] == [0,1]
            assert [row["states"] for row in report["values"]] == [[],[0],[1],[2],[],[1]]
            assert report["scope_counts"] == {"static":2,"event_interval":0,"sample":4}
        elif name == "source":
            source = evidence.bind(directory / "source.aud").read_text(encoding="utf-8")
            assert "let unused=1.0/0.0;" in source and "select(false,x,unwritten)" in source
            assert plan["parameter_count"] == plan["state_count"] == 2 and report["written_states"] == [0]
            assert any(row["scope"] == "static" and row["local_strict_fp"] for row in report["values"])
            assert any(row["input"] and row["states"] == [1] for row in report["values"])
        else:
            assert plan["processor"] == 'Quoted "name"\n\t\\\x01'
            assert plan["nodes"] == [("Constant",[0x80000000]),("Constant",[1]),("Constant",[0x7f800001]),("Neg",[2])]
            assert plan["state_count"] == plan["parameter_count"] == 0 and initial == []
            assert report["scope_counts"] == {"static":4,"event_interval":0,"sample":0}
            assert all(not row["local_strict_fp"] and not row["strict_fp_dependency"] for row in report["values"])
            assert b"\x01" not in (directory / "analysis.json").read_bytes()
        summaries[name] = {"values":len(report["values"]),"scope_counts":report["scope_counts"]}
        bindings.append({"path":relative(directory / "analysis.json"),"sha256":digest(directory / "analysis.json"),
                         "plan":relative(directory / "plan.txt"),"descriptor":relative(directory / "descriptor.bin"),
                         "values":len(report["values"]),"scope_counts":report["scope_counts"]})
    assert bindings == record["analysis_bindings"]
    return summaries


def review_cli(record,evidence):
    requests = record["analysis_requests"]
    names = ["analyze-gain","inspect-gain","analyze-poly","inspect-poly","invalid-source","invalid-policy","invalid-public"]
    assert [row["name"] for row in requests] == names
    payloads = {}
    inputs = {}
    command_indices = []
    for row in requests:
        name = row["name"]
        index = row["command_index"]
        assert type(index) is int and 0 <= index < len(record["commands"]) and index not in command_indices
        command_indices.append(index)
        command = record["commands"][index]
        argv = command["argv"]
        assert argv[1] == ("inspect" if name.startswith("inspect-") else "analyze")
        assert argv[3] == "--out" and retained(argv[4]) == retained(row["out_directory"])
        assert relative(retained(argv[0])) in record["executables"]
        expected = 1 if name.startswith("invalid-") else 0
        assert command["exit_code"] == command["expected_exit_code"] == row["expected_exit_code"] == expected
        stdout = evidence.bind(row["stdout"]["path"],row["stdout"]["sha256"]).read_text(encoding="utf-8")
        stderr = evidence.bind(row["stderr"]["path"],row["stderr"]["sha256"]).read_text(encoding="utf-8")
        assert evidence.bind(command["log"],command["sha256"]).read_text(encoding="utf-8") == stdout + stderr
        assert not retained(row["out_directory"]).exists() and not retained(row["tool_directory"]).exists()
        assert retained(row["tool_directory"]).name == "llvm-tools-must-not-exist"
        input_path = retained(argv[2])
        if row["input"] is None:
            assert name == "invalid-policy" and not input_path.exists()
            evidence.bind(input_path.parent / "source-absent.txt")
        else:
            assert retained(row["input"]["path"]) == input_path
            inputs[name] = evidence.bind(input_path,row["input"]["sha256"]).read_bytes()
        if expected == 0:
            assert not stderr and stdout
            payloads[name] = stdout
            assert argv[5:] == (["--processor","Gain"] if name.endswith("gain") else [])
        else:
            assert not stdout and stderr.startswith("error:")
            if name == "invalid-policy":
                assert argv[5:] == ["--llvm-literals","interned"]
                assert "requires internal llvm build/render" in stderr and "input.aud" not in stderr
            elif name == "invalid-public":
                assert argv[5:] == ["--abi","public"] and "--abi public currently requires build" in stderr
            else:
                assert argv[5:] == [] and inputs[name] == b"processor malformed"
    summaries = {}
    for label, source_name in [("gain","examples/gain.aud"),("poly","docs/development/C013/poly.aud")]:
        assert inputs["analyze-" + label] == inputs["inspect-" + label]
        source = record["source_archive"][source_name]
        assert inputs["analyze-" + label] == evidence.bind(source["path"],source["sha256"]).read_bytes()
        plan = parse_plan(payloads["inspect-" + label])
        # Plan dump does not print parameter defaults/count. Only used slot
        # indices matter to this CLI correspondence; no default-value proof follows.
        plan["parameter_count"] = 1 + max([args[0] for kind,args in plan["nodes"] if kind == "Parameter"],default=-1)
        report = read(retained(next(row["stdout"]["path"] for row in requests if row["name"] == "analyze-" + label)))
        assert report == derived_report(plan), f"CLI {label} raw Plan correspondence"
        if label == "gain":
            assert plan["processor"] == "Gain" and plan["nodes"] == [("Input",[]),("Parameter",[0]),("Binary",["Mul",0,1])]
            assert report["scope_counts"] == {"static":0,"event_interval":1,"sample":2}
            assert report["written_states"] == [] and report["values"][2]["parameters"] == [0]
            assert report["values"][2]["local_strict_fp"] and report["values"][2]["input"]
        else:
            assert len(report["values"]) > 27 and plan["state_count"] > 0
            assert any(row["sample_rate"] and row["parameters"] and row["scope"] == "event-interval"
                       and row["local_strict_fp"] for row in report["values"])
        summaries[label] = {"values":len(report["values"]),"scope_counts":report["scope_counts"]}
    return {"requests":7,"positive_raw_plan_correspondence":summaries,
            "missing_tool_directory":True,"output_directories_absent":True,"expected_rejections":3}


def review_inherited_receipts(record,evidence):
    regression = retained(record["test_artifact_root"])
    rows = []
    for path in sorted(regression.rglob("result.json")):
        if path.parent.parent.parent.name != ".musicalq-history":
            continue
        row = read(evidence.bind(path))
        assert row["schema"] == 1 and row["scope"] == "compiler-artifact"
        assert row["status"] in ["accepted","rejected"] and row["phase"] in ["preparation","emission","finalize"]
        assert type(row["attempt"]) is int and row["attempt"] > 0
        assert type(row["cleanup_complete"]) is bool and type(row["root_started"]) is bool
        assert path.parent.name == f'attempt-{row["attempt"]:06}' and path.parent.parent.name == row["stem"]
        assert (path.parent.parent.parent.parent / row["history"]).resolve() == path.parent.resolve()
        if row["status"] == "accepted":
            assert row["phase"] == "finalize" and row["error"] is None and row["cleanup_complete"] and row["root_started"]
        else:
            assert isinstance(row["error"],str) and row["error"]
        rows.append({"path":relative(path),"sha256":digest(path),"status":row["status"],"phase":row["phase"],
                     "stem":row["stem"],"attempt":row["attempt"],"cleanup_complete":row["cleanup_complete"]})
    assert rows == record["lifecycle_bindings"] and len(rows) == 371
    diagnostics = record["diagnostic_bindings"]
    assert len(diagnostics) == 70
    for row in diagnostics:
        report = read(evidence.bind(row["report"],row["sha256"]))
        assert row["call_count"] == len(report["calls"]) and row["accepted"] is (not bool(report["calls"]))
        obj = evidence.bind(row["object"])
        base = obj.with_suffix("")
        assert obj.is_file() and base.with_suffix(".disassembly.txt").is_file() and base.with_suffix(".commands.txt").is_file()
        if row["accepted"]:
            metadata = read(base.with_suffix(".metadata.json"))
            assert base.with_suffix(".dll").is_file() and metadata["fallback"] is False
            assert metadata["actual_maximum_stack_bytes"] == max(frame["total_bytes"] for frame in report["object_unwind_frames"])
            assert metadata["actual_maximum_stack_bytes"] < 4096
        else:
            assert not base.with_suffix(".dll").exists() and not base.with_suffix(".metadata.json").exists()
    return {"lifecycle_receipts":371,"public_diagnostics":70}


def review_common(record,evidence):
    assert record["schema"] == 1 and record["decision"] == "C021" and record["release_tests_total"] == 126
    assert sum(record["release_test_group_counts"]) == 126
    for key in ["artifact_hashes","historical_evidence_hashes","executables"]:
        evidence.mapping(record[key])
    historical = {relative(path):digest(path) for number in range(3,21)
                  for path in (ROOT / f"docs/development/C{number:03}/evidence").rglob("*")
                  if path.is_file() and "__pycache__" not in path.parts and path.suffix != ".pyc"}
    assert historical == record["historical_evidence_hashes"]
    art = ROOT / "artifacts/development-C021"
    actual = {relative(path):digest(path) for path in art.rglob("*") if path.is_file()
              and path.relative_to(art).parts[0] != "delivery"}
    assert actual == record["artifact_hashes"], "Incomplete artifact inventory"
    assert set(record["source_archive"]) == set(record["source_hashes"])
    for name, archived in record["source_archive"].items():
        assert archived["sha256"] == record["source_hashes"][name]
        evidence.bind(archived["path"],archived["sha256"])
        assert digest(retained(name)) == archived["sha256"]
    for command in record["commands"]:
        assert command["exit_code"] == command["expected_exit_code"]
        evidence.bind(command["log"],command["sha256"])
    snapshot = retained(record["attempt"]) / "pre-execution-review.md"
    assert "C021_SOURCE_PROTOCOL_ACCEPTED" in evidence.bind(snapshot).read_text(encoding="utf-8")
    assert read(evidence.bind(snapshot.parent / "pre-execution-hashes.json")) == record["source_hashes"]
    assert read(evidence.bind(snapshot.parent / "pre-execution-tools.json")) == {"hashes":record["tool_hashes"],"versions":record["tool_versions"]}
    for path in OUT.glob("attempt-*/*"):
        if path.is_file() and path.suffix != ".pyc":
            evidence.bind(path)
    predecessor = record["predecessor"]
    assert predecessor == {"path":PREVIOUS_PATH,"sha256":PREVIOUS_SHA}
    previous = read(evidence.bind(PREVIOUS_PATH,PREVIOUS_SHA))
    assert previous["decision"] == "C020" and previous["release_tests_total"] == 122
    assert record["tool_hashes"] == previous["tool_hashes"] and record["frontend_revision"] == REVISION
    assert all("22.1.8" in value for value in record["tool_versions"].values())
    prefix = previous["test_artifact_root"] + "/"
    expected = {name:value for name,value in previous["artifact_hashes"].items() if name.startswith(prefix)
                and name.endswith((".bin",".dll")) and "/output-lifecycle-unit/" not in name
                and not name.endswith(("/other-backend.dll","/user-notes/keep.bin"))
                and not ("/artifact-reuse/" in name and name.endswith(".descriptor.bin"))}
    assert len(expected) == 955
    bindings = record["legacy_generated_byte_bindings"]
    assert {row["previous_path"]:row["sha256"] for row in bindings} == expected and len(bindings) == 955
    for row in bindings:
        assert row["path"] == record["test_artifact_root"] + "/" + row["previous_path"].removeprefix(prefix)
        evidence.bind(row["path"],row["sha256"]); evidence.bind(row["previous_path"],row["sha256"])
    emissions = {name:value for name,value in previous["artifact_hashes"].items() if name.startswith(prefix)
                 and Path(name).name.startswith("public-") and name.endswith((".ll",".descriptor.bin",".metadata.json"))
                 and not name.endswith(".optimized.ll")}
    emitted = record["unchanged_public_emission_bindings"]
    assert {row["previous_path"]:row["sha256"] for row in emitted} == emissions and len(emitted) == 187
    for row in emitted:
        assert row["path"] == record["test_artifact_root"] + "/" + row["previous_path"].removeprefix(prefix)
        evidence.bind(row["path"],row["sha256"]); evidence.bind(row["previous_path"],row["sha256"])
    return previous


def main():
    target = OUT / "independent-review.json"
    assert not target.exists(), "Refusing to overwrite an independent receipt"
    evidence = Evidence()
    validation = evidence.bind(OUT / "validation.json")
    record = read(validation)
    assert record["status"] == "SELECTED_OFFLINE_DEPENDENCY_ANALYSIS_PASS"
    assert record["analysis_only"] is True and record["plan_modified"] is False
    assert record["default_changed"] is False and record["admission_changed"] is False and record["fallback"] is False
    assert record["audio_runtime_performance_measured"] is False and record["compile_time_measured"] is False
    review_common(record,evidence)
    controls = review_analysis(record,evidence)
    cli = review_cli(record,evidence)
    inherited = review_inherited_receipts(record,evidence)
    assert digest(Path(__file__)) == record["source_hashes"][relative(Path(__file__))]
    durable = {name:value for name,value in evidence.identities.items() if name not in record["source_hashes"]}
    result = {"schema":1,"status":"C021_INDEPENDENT_REVIEW_PASS","validation_sha256":digest(validation),
              "analysis_controls":controls,"cli":cli,"inherited":inherited,
              "inherited_complete_binaries":955,"public_emission_files":187,
              "source_archive_files":len(record["source_archive"]),"evidence_hashes":durable,
              "code_generated_by_reader":False,"audio_or_performance_proof":False}
    with target.open("x",encoding="utf-8",newline="\n") as output:
        output.write(json.dumps(result,indent=2,sort_keys=True)+"\n")
    print(json.dumps({"status":result["status"],"evidence_identities":len(durable),"analysis_controls":controls,"cli":cli,
                      "inherited":inherited},sort_keys=True))


if __name__ == "__main__":
    main()
