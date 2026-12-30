# Builds the release binary and runs the benchmark suite quoted in README.md.
# Usage:  powershell -ExecutionPolicy Bypass -File .\bench.ps1
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
Set-Location -Path $PSScriptRoot

cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$exe = Join-Path $PSScriptRoot "target\release\frostfall.exe"

Write-Host ""
Write-Host "== 1/4  Forest walk + procedural audio, unlocked =="
& $exe --bench 12 --sound 2>$null | Select-String "BENCH"

Write-Host "== 2/4  Forest walk, vsync on (normal play) =="
& $exe --bench 10 --vsync 2>$null | Select-String "BENCH"

Write-Host "== 3/4  Spawn 360-degree panorama, unlocked =="
& $exe --bench 11.5 --pose "-3,-22,0,1" --spin 2>$null | Select-String "BENCH"

Write-Host "== 4/4  On the frozen lake, 360-degree panorama, unlocked =="
& $exe --bench 11.5 --pose "-22,-42,0,0" --spin 2>$null | Select-String "BENCH"
