# Builds this folder, installs the result for the current user, and starts it in place of the copy that is running.
$ErrorActionPreference = 'Stop'
$cargo = Join-Path $HOME '.cargo\bin\cargo.exe'
if (-not (Test-Path $cargo)) { $cargo = 'cargo' }
Push-Location $PSScriptRoot
try {
    & $cargo build --release --locked -p smooth-shell
    if ($LASTEXITCODE -ne 0) { throw 'The build failed. What was running still is.' }
    # Not -Wait: that would also wait for the copy it starts.
    $setup = Start-Process -PassThru -FilePath (Join-Path $PSScriptRoot 'target\release\smooth.exe') -ArgumentList '--install'
    $setup.WaitForExit()
    Start-Sleep 2
    $installed = Join-Path $env:LOCALAPPDATA 'Programs\Smoother\smooth.exe'
    Get-Process smooth -ErrorAction SilentlyContinue | Where-Object Path -eq $installed | Select-Object Id, StartTime, Path
} finally { Pop-Location }
