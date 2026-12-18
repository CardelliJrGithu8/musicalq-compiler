# Claude's (CL18, 2026-11-14). The default test run: every test of this crate that needs nothing but the pinned
# toolchain, with one verdict at the end. It answers item 5 of Claude's review in ROADMAP.md ("a plain `cargo test`
# is not green"): 23 tests bind evidence that only a campaign launcher provides (an absolute artifact root that the
# launcher provisions, retained objects, frozen inputs) and fail by design without it, so a plain run cannot tell a
# regression from a missing launcher. This script runs everything else and names what it left out.
#
#   powershell -ExecutionPolicy Bypass -File scripts\default_tests.ps1
#   powershell -ExecutionPolicy Bypass -File scripts\default_tests.ps1 -Only cl18_operators,lanes
#
# -TargetDir     cargo's target directory (default: cargo's own).
# -ArtifactRoot  where each test binary writes its artifacts (default: a new folder under %TEMP%). Each binary gets
#                its own empty subfolder: the library tests need theirs to exist and to be empty.
# -Cargo         the cargo executable (default: `cargo` on PATH).
# -Only          test binaries to run (`lib` is the library's own tests); default: all.
# -LauncherBound run the 23 launcher-bound tests too (they fail outside their launchers; for comparison only).
#
# Exit code 0 when every test that ran passed, 1 otherwise. Nothing is written inside the repository.
param(
    [string]$TargetDir = "",
    [string]$ArtifactRoot = "",
    [string]$Cargo = "cargo",
    [string[]]$Only = @(),
    [switch]$LauncherBound
)
$ErrorActionPreference = "Continue"
$repo = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)

# The launcher-bound tests, by binary. Found 2026-11-11 (CL07) and unchanged since: each panics at once with
# "root provisions absolute MUSICALQ_TEST_ARTIFACT_ROOT" or needs retained campaign files.
# (PowerShell names are case-insensitive: this table must not be called $launcherBound, the switch's name.)
$boundTests = @{
    "lib" = @(
        "completion_body::tests::c035_targeted_none_code_bytes_are_exact",
        "native_public::completion_native_tests::c055_exact_source_layout_and_canonical_query_leaf_composition",
        "native_public::completion_native_tests::c055_complete_none_and_private_body_bytes_are_unchanged",
        "native_public::completion_native_arithmetic_event_tests::c060_private_refusals_and_complete_historical_bytes",
        "native_public::completion_native_event_tests::c057_private_refusals_and_complete_historical_bytes",
        "public::completion_numeric_tests::c053_historical_factories_remain_closed_for_numeric_completion",
        "public::completion_numeric_tests::c053_two_arithmetic_wrapper_objects_compile_without_generated_execution",
        "public::completion_wrapper_tests::c036_ten_complete_none_files_match",
        "native_public::completion_incoming_event_tests::c064_source_layout_success_import_and_historical_preservation",
        "native_public::completion_computed_event_tests::c068_source_layout_capture_and_historical_preservation");
    "c075_completion_public" = @(
        "c075_ordinary_api_matches_trusted_assembler_and_is_deterministic",
        "c075_program_only_admission_and_closed_defaults",
        "c075_facades_preserve_twenty_one_complete_files");
    "c083_llvm_completion" = @(
        "c083_program_only_eligibility_and_closed_defaults",
        "c083_ir_publication_and_causal_controls",
        "c083_sixteen_objects_and_complete_compatibility");
    "c144_f03_completion" = @(
        "c144_f03_reference_adapter_zero_duplicate_and_causal_controls",
        "c144_f03_compiles_certifies_and_matches_all_eleven_literal_rows",
        "c144_f03_certificates_bind_semantics_and_preserve_exact_c035_descriptor",
        "c144_f03_reference_mode_guard_restores_all_declared_caller_modes");
    "v001_queries" = @(
        "llvm_o0_query_actual_guard_and_raw_transport_probe",
        "native_query_actual_guard_and_raw_transport_probe",
        "llvm_o3_query_actual_guard_and_raw_transport_probe")
}

if (-not $ArtifactRoot) { $ArtifactRoot = Join-Path $env:TEMP ("mqc-default-tests-" + (Get-Date -Format "yyyyMMdd-HHmmss")) }
New-Item -ItemType Directory -Force -Path $ArtifactRoot | Out-Null
if ($TargetDir) { $env:CARGO_TARGET_DIR = $TargetDir }

# `-File` hands "a,b" over as one string: split it here.
$Only = @($Only | ForEach-Object { $_ -split "," } | Where-Object { $_ })
$names = @("lib") + (Get-ChildItem (Join-Path $repo "tests") -Filter *.rs | Sort-Object Name | ForEach-Object { $_.BaseName })
if ($Only.Count -gt 0) { $names = $names | Where-Object { $Only -contains $_ } }

$passed = 0; $failed = @(); $skipped = 0; $broken = @()
Push-Location $repo
try {
    foreach ($name in $names) {
        $root = Join-Path $ArtifactRoot $name
        New-Item -ItemType Directory -Force -Path $root | Out-Null
        $env:MUSICALQ_TEST_ARTIFACT_ROOT = $root
        $selection = if ($name -eq "lib") { "--lib --bins" } else { "--test $name" }
        $skips = ""
        if (-not $LauncherBound -and $boundTests.ContainsKey($name)) {
            $skips = " -- " + (($boundTests[$name] | ForEach-Object { "--skip $_" }) -join " ")
            $skipped += $boundTests[$name].Count
        }
        $log = Join-Path $ArtifactRoot "$name.log"
        & cmd /c "`"$Cargo`" test --release --locked $selection$skips > `"$log`" 2>&1"
        $code = $LASTEXITCODE
        $results = Select-String -Path $log -Pattern '^test result: \w+\. (\d+) passed; (\d+) failed'
        $ok = 0; $bad = 0
        foreach ($result in $results) { $ok += [int]$result.Matches[0].Groups[1].Value; $bad += [int]$result.Matches[0].Groups[2].Value }
        $passed += $ok
        if ($bad -gt 0) { $failed += (Select-String -Path $log -Pattern '^test (\S+) \.\.\. FAILED' | ForEach-Object { "$name::" + $_.Matches[0].Groups[1].Value }) }
        if ($code -ne 0 -and $bad -eq 0) { $broken += $name }
        "{0,-44} {1,4} passed {2,3} failed{3}" -f $name, $ok, $bad, $(if ($code -ne 0 -and $bad -eq 0) { "   DID NOT RUN (see $log)" } else { "" })
    }
} finally { Pop-Location }

""
# A run in which no test ran is not green.
if ($failed.Count -eq 0 -and $broken.Count -eq 0 -and $passed -gt 0) {
    "DEFAULT SUITE GREEN: $passed passed; $skipped launcher-bound tests not run. Logs: $ArtifactRoot"
    exit 0
}
"DEFAULT SUITE RED: $passed passed, $($failed.Count) failed, $($broken.Count) binaries did not run; $skipped launcher-bound tests not run. Logs: $ArtifactRoot"
$failed | ForEach-Object { "  failed: $_" }
$broken | ForEach-Object { "  did not run: $_" }
exit 1
