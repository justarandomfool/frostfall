# Builds the release binary and runs the benchmark suite quoted in README.md.
# Usage:  powershell -ExecutionPolicy Bypass -File .\bench.ps1
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
Set-Location -Path $PSScriptRoot

cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$exe = Join-Path $PSScriptRoot "target\release\frostfall.exe"

Write-Host ""
Write-Host "== 1/8  Forest walk + procedural audio, unlocked =="
& $exe --bench 12 --sound --noconfig 2>$null | Select-String "BENCH"

Write-Host "== 2/8  Forest walk, vsync on (normal play) =="
& $exe --bench 10 --vsync --noconfig 2>$null | Select-String "BENCH"

Write-Host "== 3/8  Spawn 360-degree panorama, unlocked =="
& $exe --bench 11.5 --pose "-3,-22,0,1" --spin --noconfig 2>$null | Select-String "BENCH"

Write-Host "== 4/8  On the frozen lake, 360-degree panorama, unlocked =="
& $exe --bench 11.5 --pose "-22,-42,0,0" --spin --noconfig 2>$null | Select-String "BENCH"

Write-Host "== 5/8  Frostfen hub, 360-degree panorama, unlocked =="
& $exe --bench 11.5 --pose "22,-130,185,-4" --spin --noconfig 2>$null | Select-String "BENCH"

Write-Host "== 6/8  Night at spawn, 360-degree panorama, unlocked =="
& $exe --bench 11.5 --night --pose "-3,-22,0,1" --spin --noconfig 2>$null | Select-String "BENCH"

Write-Host "== 7/8  Campfire glade by day, 360-degree panorama, unlocked =="
& $exe --bench 11.5 --pose "-1,-20,32,-10" --spin --noconfig 2>$null | Select-String "BENCH"

Write-Host "== 8/8  Campfire glade at night, 360-degree panorama, unlocked =="
& $exe --bench 11.5 --night --pose "-1,-20,32,-10" --spin --noconfig 2>$null | Select-String "BENCH"
