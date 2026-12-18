"""Independent read-only C019 COFF observations; never generates or loads code."""
import hashlib
import json
from pathlib import Path
import struct

ROOT = Path(__file__).resolve().parents[4]


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


class Coff:
    def __init__(self, raw):
        self.raw = raw
        machine, count, _, symptr, nsyms, optional, _ = self.get("<HHIIIHH", 0)
        assert machine == 0x8664 and optional == 0 and 0 < count <= 96, "Outside standard AMD64 COFF scope"
        self.part(20, count * 40)
        assert symptr >= 20 + count * 40
        self.part(symptr, nsyms * 18)
        strings_at = symptr + nsyms * 18
        strings_size, = self.get("<I", strings_at)
        assert strings_size >= 4
        self.strings = self.part(strings_at, strings_size)
        self.symbols = {}
        index = 0
        while index < nsyms:
            at = symptr + index * 18
            name = self.name(self.part(at, 8))
            value, section, typ, storage, aux = self.get("<IhHBB", at + 8)
            assert index + 1 + aux <= nsyms
            assert -2 <= section <= count
            self.symbols[index] = {"name": name, "value": value, "section": section,
                                   "type": typ, "storage": storage}
            index += 1 + aux
        self.sections = []
        for index in range(count):
            at = 20 + 40 * index
            word = self.part(at, 8)
            if word[:1] == b"/":
                offset = int(word.split(b"\0", 1)[0][1:].decode("ascii"))
                name = self.string(offset)
            else:
                name = word.split(b"\0", 1)[0].decode("ascii")
            size, rawptr, relocptr, _, nreloc, _, flags = self.get("<IIIIHHI", at + 16)
            assert nreloc != 0xffff and not flags & 0x01000000, "Relocation overflow outside scope"
            data = self.part(rawptr, size) if rawptr else b""
            assert rawptr or not flags & 0x20000000 or size == 0
            relocations = {}
            for ordinal in range(nreloc):
                offset, target, typ = self.get("<IIH", relocptr + ordinal * 10)
                assert offset < size and target in self.symbols and offset not in relocations
                relocations[offset] = (target, typ)
            self.sections.append({"name": name, "size": size, "data": data,
                                  "flags": flags, "relocations": relocations})

    def part(self, at, size):
        assert 0 <= at <= len(self.raw) and 0 <= size <= len(self.raw) - at, "Truncated COFF extent"
        return self.raw[at:at + size]

    def get(self, fmt, at):
        return struct.unpack(fmt, self.part(at, struct.calcsize(fmt)))

    def string(self, offset):
        assert 4 <= offset < len(self.strings)
        end = self.strings.index(0, offset)
        return self.strings[offset:end].decode("ascii")

    def name(self, word):
        if word[:4] == b"\0" * 4:
            return self.string(struct.unpack("<I", word[4:])[0])
        return word.split(b"\0", 1)[0].decode("ascii")

    def resolve_pdata(self, section, offset):
        target, typ = section["relocations"][offset]
        assert typ == 3, "Expected AMD64_ADDR32NB .pdata relocation"
        symbol = self.symbols[target]
        assert symbol["section"] > 0
        addend, = struct.unpack_from("<I", section["data"], offset)
        result = symbol["value"] + addend
        target_section = self.sections[symbol["section"] - 1]
        assert result <= target_section["size"]
        return symbol["section"], result

    def function_name(self, section, offset):
        candidates = [s["name"] for s in self.symbols.values()
                      if s["section"] == section and s["value"] == offset and s["type"] == 0x20]
        assert len(candidates) == 1, "Expected one named function at .pdata begin"
        return candidates[0]

    def frames(self):
        result = []
        for section in self.sections:
            if section["name"] != ".pdata":
                continue
            assert len(section["data"]) == section["size"] and section["size"] % 12 == 0
            assert set(section["relocations"]) == set(range(0, section["size"], 4))
            for offset in range(0, section["size"], 12):
                text_index, begin = self.resolve_pdata(section, offset)
                end_index, end = self.resolve_pdata(section, offset + 4)
                unwind_index, unwind = self.resolve_pdata(section, offset + 8)
                assert text_index == end_index and begin < end
                text = self.sections[text_index - 1]
                xdata = self.sections[unwind_index - 1]
                assert text["flags"] & 0x20000000 and not xdata["flags"] & 0x20000000
                data = xdata["data"]
                assert unwind % 4 == 0 and unwind + 4 <= len(data)
                version, prolog, codes, frame = data[unwind:unwind + 4]
                assert version == 1 and frame == 0 and prolog <= end - begin
                assert unwind + 4 + ((codes + 1) // 2) * 4 <= len(data)
                allocation = pushes = 0
                index = 0
                last = prolog
                saves = []
                while index < codes:
                    at = unwind + 4 + index * 2
                    code_offset, encoding = data[at:at + 2]
                    assert code_offset <= last
                    last = code_offset
                    op, info = encoding & 15, encoding >> 4
                    used = 1
                    if op == 0:
                        assert info in [3, 5, 6, 7, 12, 13, 14, 15]
                        pushes += 8
                    elif op == 1:
                        assert info in [0, 1]
                        used = 2 if info == 0 else 3
                        assert index + used <= codes
                        amount = struct.unpack_from("<H" if info == 0 else "<I", data, at + 2)[0]
                        if info == 0:
                            amount *= 8
                        assert amount > 0 and amount % 8 == 0
                        allocation += amount
                    elif op == 2:
                        allocation += info * 8 + 8
                    elif op in [4, 5, 8, 9]:
                        assert (info in [3, 5, 6, 7, 12, 13, 14, 15]) if op in [4, 5] else (6 <= info <= 15)
                        used = 2 if op in [4, 8] else 3
                        assert index + used <= codes
                        amount = struct.unpack_from("<H" if used == 2 else "<I", data, at + 2)[0]
                        if used == 2:
                            amount *= 8 if op == 4 else 16
                        saves.append((amount, 8 if op in [4, 5] else 16))
                    else:
                        raise AssertionError("Unwind form outside fixed-frame scope")
                    index += used
                assert all(at + size <= allocation + pushes for at, size in saves)
                result.append({"function": self.function_name(text_index, begin), "text_section": text_index,
                               "begin": begin, "end": end, "allocation_bytes": allocation,
                               "push_bytes": pushes, "stack_bytes": allocation + pushes})
        assert result, "Expected compiler-owned public .pdata records"
        return result

    def direct_external_relocations(self):
        result = []
        for section_index, section in enumerate(self.sections, 1):
            if not section["flags"] & 0x20000000:
                continue
            for offset, (target, typ) in section["relocations"].items():
                symbol = self.symbols[target]
                if symbol["section"] != 0 or symbol["storage"] != 2 or symbol["value"] != 0:
                    continue
                if (typ == 4 and 1 <= offset and offset + 4 <= len(section["data"])
                        and section["data"][offset - 1] == 0xe8 and section["data"][offset:offset + 4] == b"\0" * 4):
                    result.append({"text_section": section_index, "call_offset": offset - 1,
                                   "relocation_offset": offset, "symbol": symbol["name"],
                                   "classification": "stack_probe" if symbol["name"] == "__chkstk" else "external_helper"})
        return result


def listing_calls(listing, coff):
    """Join decoded instruction boundaries to independently read raw bytes."""
    calls = []
    section_name = ""
    targets = {(entry["text_section"], entry["call_offset"]): entry
               for entry in coff.direct_external_relocations()}
    for line in listing.splitlines():
        if line.startswith("Disassembly of section ") and line.endswith(":"):
            section_name = line[len("Disassembly of section "):-1]
        if not any(word in ["call", "callq"] for word in line.split()):
            continue
        assert ":" in line, "Selected control call lacks an instruction address"
        before, after = line.split(":", 1)
        offset = int(before.strip(), 16)
        sections = [(index, s) for index, s in enumerate(coff.sections, 1)
                    if s["name"] == section_name and s["flags"] & 0x20000000]
        assert len(sections) == 1, "Selected control has ambiguous executable listing section"
        section_index, section = sections[0]
        instruction = []
        for word in after.split():
            if len(word) != 2 or any(c not in "0123456789abcdefABCDEF" for c in word):
                break
            instruction.append(int(word, 16))
        instruction = bytes(instruction)
        assert instruction and section["data"][offset:offset + len(instruction)] == instruction
        target = targets.get((section_index, offset))
        assert target and len(instruction) == 5 and instruction[0] == 0xe8, "Selected control has unexpected indirect/unresolved call"
        calls.append({"section": section_name, "offset": offset,
                      "classification": "stack_probe" if target["symbol"] == "__chkstk" else "helper_call",
                      "symbol": target["symbol"], "relocation_type": 4,
                      "evidence": "coff-e8-rel32-undefined-external"})
    assert len(calls) == len(targets), "Raw E8 relocation lacks a matching decoded call boundary"
    return calls


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        assert key not in result, "Duplicate JSON field"
        result[key] = value
    return result


def read_json(path):
    def invalid(value):
        raise AssertionError(f"Non-JSON numeric literal: {value}")
    return json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_object,
                      parse_constant=invalid)


def compare_report(object_path, listing_path, report_path, context_bytes):
    coff = Coff(object_path.read_bytes())
    frames = coff.frames()
    expected_frames = [{"function": entry["function"], "section": coff.sections[entry["text_section"] - 1]["name"],
                        "begin": entry["begin"], "end": entry["end"],
                        "allocation_bytes": entry["allocation_bytes"], "push_bytes": entry["push_bytes"],
                        "total_bytes": entry["stack_bytes"]} for entry in frames]
    calls = listing_calls(listing_path.read_text(encoding="utf-8"), coff)
    report = read_json(report_path)
    assert set(report) == {"schema", "status", "diagnostic_error", "stack_source", "machine_instructions_verified",
                           "linked_image_admission", "stack_bound_exclusive", "context_bookkeeping_bytes",
                           "prelink_call_gate", "disassembly_call_count", "object_unwind_frames", "calls"}
    assert report["schema"] == 1 and report["status"] == "complete" and report["diagnostic_error"] is None
    assert report["stack_source"] == "coff-unwind" and report["machine_instructions_verified"] is False
    assert report["linked_image_admission"] == "not-checked" and report["stack_bound_exclusive"] == 4096
    assert report["context_bookkeeping_bytes"] == context_bytes
    assert report["prelink_call_gate"] == ("rejected" if calls else "passed")
    assert report["disassembly_call_count"] == len(calls) and report["calls"] == calls
    assert report["object_unwind_frames"] == expected_frames
    return {"object": object_path.relative_to(ROOT).as_posix(), "object_sha256": digest(object_path),
            "listing": listing_path.relative_to(ROOT).as_posix(), "listing_sha256": digest(listing_path),
            "report": report_path.relative_to(ROOT).as_posix(), "report_sha256": digest(report_path),
            "frames": expected_frames, "calls": calls}


def contained(name):
    candidate = ROOT / name
    candidate.resolve().relative_to(ROOT.resolve())
    assert candidate.is_file()
    return candidate


def main():
    out = Path(__file__).resolve().parent
    destination = out / "independent-review.json"
    assert not destination.exists(), "Refusing to overwrite independent C019 receipt"
    record_path = out / "validation.json"
    record_hash = digest(record_path)
    record = read_json(record_path)
    assert record["schema"] == 1 and record["decision"] == "C019"
    assert record["status"] == "SELECTED_PUBLIC_OBJECT_DIAGNOSTICS_PASS"
    assert record["diagnostic_only"] is True and record["default_changed"] is False
    assert record["admission_changed"] is False and record["fallback"] is False
    assert record["release_tests_total"] == 116 and sum(record["release_test_group_counts"]) == 116
    assert record["audio_runtime_performance_measured"] is False and record["compile_time_measured"] is False
    evidence = {record_path.relative_to(ROOT).as_posix(): record_hash}
    for group in ["artifact_hashes", "historical_evidence_hashes", "control_hashes", "executables"]:
        for name, value in record[group].items():
            assert digest(contained(name)) == value, f"Changed frozen {group}: {name}"
            assert name not in evidence or evidence[name] == value
            evidence[name] = value
    for name, identity in record["source_archive"].items():
        assert identity["sha256"] == record["source_hashes"][name]
        assert digest(contained(identity["path"])) == identity["sha256"]
        assert digest(contained(name)) == identity["sha256"], f"Current source differs during review: {name}"
        evidence[identity["path"]] = identity["sha256"]
    handoff = record["incoming_handoff"]
    assert digest(contained(handoff["path"])) == handoff["sha256"]
    evidence[handoff["path"]] = handoff["sha256"]
    for command in record["commands"]:
        assert command["exit_code"] == 0 and digest(contained(command["log"])) == command["sha256"]
        evidence[command["log"]] = command["sha256"]
    predecessor = record["predecessor"]
    assert digest(contained(predecessor["path"])) == predecessor["sha256"]
    evidence[predecessor["path"]] = predecessor["sha256"]
    pretools_path = contained(record["attempt"] + "/pre-execution-tools.json")
    assert read_json(pretools_path) == {"hashes": record["tool_hashes"], "versions": record["tool_versions"]}
    evidence[pretools_path.relative_to(ROOT).as_posix()] = digest(pretools_path)
    assert len(record["legacy_generated_byte_bindings"]) == 949
    inherited_counts = {".bin": 0, ".dll": 0}
    for row in record["legacy_generated_byte_bindings"]:
        assert digest(contained(row["path"])) == row["sha256"] == digest(contained(row["previous_path"]))
        inherited_counts[Path(row["path"]).suffix] += 1
        evidence[row["previous_path"]] = row["sha256"]
    assert inherited_counts == {".bin": 585, ".dll": 364}
    for row in record["unchanged_public_emission_bindings"]:
        assert digest(contained(row["path"])) == row["sha256"] == digest(contained(row["previous_path"]))
        evidence[row["previous_path"]] = row["sha256"]
    sidecars = record["diagnostic_bindings"]
    expected_sidecars = {name for name in record["artifact_hashes"]
                        if name.startswith(record["test_artifact_root"] + "/")
                        and Path(name).name.startswith("public-") and name.endswith(".object-diagnostics.json")}
    assert len(sidecars) == len(expected_sidecars) and {row["report"] for row in sidecars} == expected_sidecars
    accepted = rejected = 0
    for row in sidecars:
        report_path = contained(row["report"])
        assert digest(report_path) == row["sha256"]
        report = read_json(report_path)
        assert report["schema"] == 1 and report["status"] == "complete" and report["diagnostic_error"] is None
        assert report["stack_source"] == "coff-unwind" and report["machine_instructions_verified"] is False
        assert report["linked_image_admission"] == "not-checked" and report["stack_bound_exclusive"] == 4096
        count = len(report["calls"])
        assert count == report["disassembly_call_count"] == row["call_count"]
        assert report["prelink_call_gate"] == ("rejected" if count else "passed") and row["accepted"] is (count == 0)
        object_path = contained(row["object"])
        assert report_path.name == object_path.stem + ".object-diagnostics.json"
        listing_path = object_path.with_suffix(".disassembly.txt")
        listing = listing_path.read_text(encoding="utf-8")
        assert sum(any(word in ["call", "callq"] for word in line.split()) for line in listing.splitlines()) == count
        assert object_path.with_suffix(".dll").is_file() == (count == 0)
        for frame in report["object_unwind_frames"]:
            assert frame["begin"] < frame["end"] and frame["allocation_bytes"] + frame["push_bytes"] == frame["total_bytes"]
        if count:
            rejected += 1
            assert '"/dll"' not in object_path.with_suffix(".commands.txt").read_text(encoding="utf-8")
        else:
            accepted += 1
            metadata = read_json(object_path.with_suffix(".metadata.json"))
            assert metadata["declared_native_frame"] == report["context_bookkeeping_bytes"]
            assert metadata["actual_maximum_stack_bytes"] == max(frame["total_bytes"] for frame in report["object_unwind_frames"])
            assert metadata["actual_maximum_stack_bytes"] < 4096 and metadata["fallback"] is False
    assert accepted > 0 and rejected > 0
    observed = []
    assert len(record["inspections"]) == 6
    assert {row["name"] for row in record["inspections"]} == {
        "lifecycle-memset", "probe-ordinary", "probe-events", "accepted-ordinary", "accepted-events", "native-events"}
    expected_processes = {"lifecycle-memset": {"aud_process": (2152, 64, 2216)},
                          "probe-ordinary": {"aud_process": (4840, 64, 4904)},
                          "probe-events": {"aud_process": (4840, 64, 4904), "aud_process_events": (4936, 64, 5000)},
                          "accepted-ordinary": {"aud_process": (3816, 32, 3848)},
                          "accepted-events": {"aud_process": (3816, 32, 3848), "aud_process_events": (3912, 32, 3944)},
                          "native-events": {"aud_process": (680, 0, 680), "aud_process_events": (712, 0, 712)}}
    for row in record["inspections"]:
        base = ROOT / row["base"]
        report_path = contained(row["report"])
        assert digest(report_path) == row["sha256"]
        result = compare_report(base.with_suffix(".obj"), base.with_suffix(".disassembly.txt"), report_path, row["context"])
        assert bool(result["calls"]) == row["rejected"]
        assert base.with_suffix(".dll").is_file() == (not row["rejected"])
        frames = {frame["function"]: frame for frame in result["frames"]}
        for function, expected in expected_processes[row["name"]].items():
            frame = frames[function]
            assert (frame["allocation_bytes"], frame["push_bytes"], frame["total_bytes"]) == expected
        if row["name"] == "lifecycle-memset":
            assert [call["symbol"] for call in result["calls"]] == ["memset"]
            assert (frames["aud_prepare"]["allocation_bytes"], frames["aud_prepare"]["push_bytes"], frames["aud_prepare"]["total_bytes"]) == (40, 16, 56)
        elif row["rejected"]:
            assert all(call["symbol"] == "__chkstk" for call in result["calls"])
            assert len(result["calls"]) == (2 if row["name"] == "probe-events" else 1)
        observed.append({"name": row["name"], "rejected": row["rejected"], **result})
    attempts = []
    for attempt in sorted(out.glob("attempt-*")):
        status_path = attempt / "status.json"
        status = read_json(status_path)
        for path in sorted(attempt.rglob("*")):
            if path.is_file() and "__pycache__" not in path.parts and path.suffix != ".pyc":
                evidence[path.relative_to(ROOT).as_posix()] = digest(path)
        if status["status"] == "REJECTED_RETAINED":
            assert (attempt / "ROOT_CAUSE.md").is_file(), "Failed attempt lacks a cause note"
            assert set(status["source_archive"]) == set(status["source_hashes"])
            for name, identity in status["source_archive"].items():
                assert digest(contained(identity["path"])) == identity["sha256"] == status["source_hashes"][name]
                evidence[identity["path"]] = identity["sha256"]
            for command in status["commands"]:
                assert digest(contained(command["log"])) == command["sha256"]
            assert any(command["exit_code"] != 0 for command in status["commands"])
        else:
            assert status["status"] == record["status"] and attempt.relative_to(ROOT).as_posix() == record["attempt"]
        attempts.append({"path": attempt.relative_to(ROOT).as_posix(), "status": status["status"]})
    assert attempts and sum(row["status"] == record["status"] for row in attempts) == 1
    assert digest(record_path) == record_hash
    # Retain archive identities, never mutable current source or target paths.
    live_source_names = set(record["source_hashes"])
    evidence = {name: value for name, value in evidence.items() if name not in live_source_names}
    reader_path = Path(__file__).resolve()
    reader_name = reader_path.relative_to(ROOT).as_posix()
    evidence[reader_name] = digest(reader_path)
    receipt = {"schema": 1, "decision": "C019", "status": "C019_INDEPENDENT_REVIEW_PASS",
               "validation_sha256": record_hash, "reader_source_path": reader_name,
               "reader_source_sha256": digest(reader_path), "inherited_equal": inherited_counts,
               "sidecar_structural_checks": {"count": len(sidecars), "accepted": accepted, "rejected": rejected},
               "retained_attempts": attempts,
               "raw_object_inspections": observed, "evidence_hashes": dict(sorted(evidence.items())),
               "compiler_assembler_linker_loader_invoked": False, "new_machine_instruction_proof": False}
    with destination.open("x", encoding="utf-8", newline="\n") as stream:
        json.dump(receipt, stream, indent=2)
        stream.write("\n")
    print(json.dumps({"status": receipt["status"], "raw_objects": len(observed), "evidence_hashes": len(evidence),
                      "receipt_sha256": digest(destination)}))


if __name__ == "__main__":
    main()
