# The native side of the measurements, on this PC, for each test photo:
#
# 1. emberline-cli itself (the repository's release build): `job new` and
#    `job export`, timed, with the process's peak working set as Windows
#    counts it, sampled every 5 ms until it ends. Its files go to
#    out/cli/<photo>/.
# 2. native-bench, the spike's runner in-process, on every thread the
#    machine has: the same calls the browser makes, with the engine's peak
#    allocation counted the same way. Files to out/native/<photo>/.
# 3. native-bench again, pinned to one processor from the start
#    (start /affinity 1), as near as Windows gets to the browser's one
#    thread. The engine still starts 32 threads, which take turns.
#
# Run from spikes/web/bench after ../build.ps1 and a release build of the
# command line (cargo build --release -p emberline-cli at the repository's
# root). Writes results/native.json.
param([string[]]$Files = @("photo-12mp.jpg", "photo-12mp.png", "photo-12mp.heic", "photo-45mp.jpg", "photo-45mp.png", "photo-45mp.heic"), [int]$Runs = 3)
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
$spike = Resolve-Path ..
$cli = Resolve-Path ../../../target/release/emberline-cli.exe
$bench = Resolve-Path ../target/release/native-bench.exe
$photos = Join-Path $spike photos

function Measure-Process([string]$exe, [string[]]$arguments) {
  $info = [System.Diagnostics.ProcessStartInfo]::new($exe)
  foreach ($a in $arguments) { $info.ArgumentList.Add($a) }
  $info.RedirectStandardOutput = $true
  $info.RedirectStandardError = $true
  $info.UseShellExecute = $false
  $clock = [System.Diagnostics.Stopwatch]::StartNew()
  $p = [System.Diagnostics.Process]::Start($info)
  $out = $p.StandardOutput.ReadToEndAsync()
  $err = $p.StandardError.ReadToEndAsync()
  $peak = 0
  while (-not $p.HasExited) {
    try { $p.Refresh(); if ($p.PeakWorkingSet64 -gt $peak) { $peak = $p.PeakWorkingSet64 } } catch {}
    Start-Sleep -Milliseconds 5
  }
  $p.WaitForExit()
  $clock.Stop()
  if ($p.ExitCode -ne 0) { throw "$exe $($arguments -join ' ') failed: $($err.Result)" }
  [pscustomobject]@{ ms = $clock.Elapsed.TotalMilliseconds; peak_working_set_bytes = $peak; stdout = $out.Result }
}

$results = @()
foreach ($file in $Files) {
  $stem = [System.IO.Path]::GetFileNameWithoutExtension($file)
  $tag = $file -replace '\.', '-'
  $picture = Join-Path $photos $file
  $draft = Join-Path $photos "$tag.draft.json"
  $cliOut = Join-Path $spike "out/cli/$tag"
  Remove-Item -Recurse -Force $cliOut -ErrorAction SilentlyContinue
  if (Test-Path $draft) { Remove-Item $draft }

  $new = Measure-Process $cli @("job", "new", "--source", "photo", "--name", $stem, "--picture", $picture, "--material", "wood", "--output", $draft)
  $exports = @()
  for ($i = 0; $i -lt $Runs; $i++) {
    Remove-Item -Recurse -Force $cliOut -ErrorAction SilentlyContinue
    $exports += Measure-Process $cli @("job", "export", $draft, "--output", $cliOut)
  }
  $cliFiles = Get-ChildItem $cliOut | ForEach-Object { [pscustomobject]@{ name = $_.Name; bytes = $_.Length; sha256 = (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower() } }

  $all = (Measure-Process $bench @($picture, "photo", "wood", (Join-Path $spike "out/native/$tag"), "$Runs")).stdout | ConvertFrom-Json
  # The empty "" is start's window title; without it the first quoted
  # argument is taken as one, and the program is not what is started.
  $one = cmd /c "start `"`" /b /wait /affinity 1 `"$bench`" `"$picture`" photo wood `"$(Join-Path $spike "out/native-1/$tag")`" $Runs" | Out-String | ConvertFrom-Json

  $results += [pscustomobject]@{
    file = $file
    cli = [pscustomobject]@{
      job_new_ms = $new.ms
      job_export_ms = @($exports | ForEach-Object { $_.ms })
      job_export_peak_working_set_bytes = ($exports | Measure-Object -Property peak_working_set_bytes -Maximum).Maximum
      files = $cliFiles
    }
    native_all_threads = $all
    native_one_processor = $one
  }
  $median = ($exports | ForEach-Object { $_.ms } | Sort-Object)[[math]::Floor($Runs / 2)]
  "{0}: cli export {1:N0} ms, peak {2:N0} MB; in-process open {3:N0} + export {4:N0} ms on {5} threads; pinned to one: {6:N0} + {7:N0} ms" -f $file, $median, (($exports | Measure-Object -Property peak_working_set_bytes -Maximum).Maximum / 1MB), ($all.runs | ForEach-Object open_ms | Sort-Object)[1], ($all.runs | ForEach-Object export_ms | Sort-Object)[1], $all.threads, ($one.runs | ForEach-Object open_ms | Sort-Object)[1], ($one.runs | ForEach-Object export_ms | Sort-Object)[1]
}
New-Item -ItemType Directory -Force results | Out-Null
$results | ConvertTo-Json -Depth 8 | Set-Content -Encoding utf8NoBOM results/native.json
