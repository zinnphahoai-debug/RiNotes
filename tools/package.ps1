$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $repoRoot
try {
    $running = Get-Process -Name 'rinotes' -ErrorAction SilentlyContinue
    if ($running) {
        Write-Host 'Stopping running rinotes process(es)...'
        foreach ($proc in $running) {
            if ($proc.MainWindowHandle -ne [IntPtr]::Zero) {
                $null = $proc.CloseMainWindow()
            }
        }
        $running | Wait-Process -Timeout 2 -ErrorAction SilentlyContinue
        $stillRunning = Get-Process -Name 'rinotes' -ErrorAction SilentlyContinue
        if ($stillRunning) {
            $stillRunning | Stop-Process -Force -ErrorAction SilentlyContinue
            $stillRunning | Wait-Process -Timeout 3 -ErrorAction SilentlyContinue
        }
    }

    Write-Host 'Building rinotes-app (release)...'
    cargo build --release -p rinotes-app
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release -p rinotes-app failed with exit code $LASTEXITCODE"
    }

    $appExePath = (Resolve-Path 'target\release\rinotes.exe').Path
    $env:RINOTES_EXE = $appExePath

    Write-Host 'Building rinotes-setup (release, bundled)...'
    cargo build --release -p rinotes-setup
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release -p rinotes-setup failed with exit code $LASTEXITCODE"
    }

    $setupExePath = (Resolve-Path 'target\release\RiNotes-Setup.exe').Path

    Write-Host ''
    Write-Host '=== Packaged Artifacts ==='
    foreach ($artifactPath in @($appExePath, $setupExePath)) {
        $item = Get-Item -LiteralPath $artifactPath
        $hash = (Get-FileHash -LiteralPath $artifactPath -Algorithm SHA256).Hash
        $ver = [System.Diagnostics.FileVersionInfo]::GetVersionInfo($artifactPath)

        Write-Host "Path:            $($item.FullName)"
        Write-Host "Size:            $($item.Length) bytes ($([math]::Round($item.Length / 1KB, 1)) KB)"
        Write-Host "SHA-256:         $hash"
        Write-Host "FileDescription: $($ver.FileDescription)"
        Write-Host "ProductName:     $($ver.ProductName)"
        Write-Host "FileVersion:     $($ver.FileVersion)"
        Write-Host "ProductVersion:  $($ver.ProductVersion)"
        Write-Host "InternalName:    $($ver.InternalName)"
        Write-Host "OriginalFile:    $($ver.OriginalFilename)"
        Write-Host ''
    }
}
finally {
    Pop-Location
}
