$taskRoot = Split-Path $PSScriptRoot -Parent
$taskRust = Join-Path $taskRoot '..\MusicalQ\.tools'
$env:RUSTUP_HOME = (Resolve-Path (Join-Path $taskRust 'rustup')).Path
$env:CARGO_HOME = Join-Path $taskRoot '.tools\cargo'
$env:PATH = "$(Join-Path $taskRust 'cargo\bin');C:\Program Files\LLVM\bin;$env:PATH"
