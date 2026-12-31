# Regression tests for Get-InstalledEngines / Stop-InstalledEngines / Get-InstalledSettingsGui
# under Set-StrictMode -Version 2.0 with 0, 1, and 2 matching processes (Issue #2).
# Keep this file pure ASCII so Windows PowerShell 5.1 (CP1252) never misparses UTF-8 without BOM.
$ErrorActionPreference = 'Stop'
$dist = Join-Path $PSScriptRoot '..\dist'
$fail = 0

foreach ($name in 'install.ps1', 'apply-update.ps1', 'uninstall.ps1') {
    $path = (Resolve-Path (Join-Path $dist $name)).Path
    $text = [System.IO.File]::ReadAllText($path, [System.Text.Encoding]::UTF8)
    $errors = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseInput($text, $path, [ref]$null, [ref]$errors)
    if ($errors -and $errors.Count -gt 0) {
        $fail++
        Write-Host "FAIL $name parse error: $($errors[0].Message)"
        continue
    }
    $funcs = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and
        $n.Name -in 'Get-InstalledEngines', 'Stop-InstalledEngines', 'Get-InstalledSettingsGui' }, $true))
    $defs = @($funcs | ForEach-Object { $_.Extent.Text })
    if ($defs.Count -eq 0) {
        $fail++
        Write-Host "FAIL $name no target functions extracted"
        continue
    }
    foreach ($case in 0, 1, 2) {
        $script = {
            param($defs, $count)
            Set-StrictMode -Version 2.0
            $ExeName = 'imserver.exe'
            function Say($m) { }
            foreach ($d in $defs) { . ([scriptblock]::Create($d)) }
            # Mock Get-Process to return $count matching engine processes, $count matching settings GUI processes, and 1 unrelated process.
            $baseDir = Join-Path ([System.IO.Path]::GetTempPath()) 'nagi-strictmode-test'
            $otherDir = Join-Path ([System.IO.Path]::GetTempPath()) 'nagi-strictmode-other'
            $enginePrefix = Join-Path $baseDir 'imserver.exe'
            $guiPrefix = Join-Path $baseDir 'nagi-settings.exe'
            $hits = @()
            for ($i = 0; $i -lt $count; $i++) {
                $hits += [pscustomobject]@{ Path = $enginePrefix; Id = 100 + $i }
                $hits += [pscustomobject]@{ Path = $guiPrefix; Id = 200 + $i }
            }
            function Get-Process { param($ErrorAction) $hits + @([pscustomobject]@{ Path = $otherDir; Id = 999 }) }
            $stopped = New-Object System.Collections.ArrayList
            function Stop-Process { param([int]$Id, [switch]$Force, $ErrorAction) [void]$stopped.Add($Id) }

            $got = @(Get-InstalledEngines $baseDir)
            if ($got.Count -ne $count) { throw "Get-InstalledEngines: expected $count, got $($got.Count)" }
            foreach ($item in $got) {
                if ($item -is [array]) { throw "Get-InstalledEngines returned nested array (count=$count)" }
                if ($null -eq $item.Id) { throw "Get-InstalledEngines item missing Id (count=$count)" }
            }

            if (Get-Command Stop-InstalledEngines -ErrorAction SilentlyContinue) {
                Stop-InstalledEngines $baseDir
                if ($stopped.Count -ne $count) { throw "Stop-InstalledEngines: expected $count stops, got $($stopped.Count)" }
            } else {
                foreach ($p in @(Get-InstalledEngines $baseDir)) {
                    Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
                }
                if ($stopped.Count -ne $count) { throw "uninstall engine loop: expected $count stops, got $($stopped.Count)" }
            }

            if (Get-Command Get-InstalledSettingsGui -ErrorAction SilentlyContinue) {
                $stoppedGui = New-Object System.Collections.ArrayList
                foreach ($p in @(Get-InstalledSettingsGui $baseDir)) {
                    if ($p -is [array]) { throw "Get-InstalledSettingsGui returned nested array (count=$count)" }
                    [void]$stoppedGui.Add([int]$p.Id)
                }
                if ($stoppedGui.Count -ne $count) { throw "Get-InstalledSettingsGui: expected $count, got $($stoppedGui.Count)" }
            }
        }
        try {
            & $script $defs $case
            Write-Host "OK   $name  count=$case"
        } catch {
            $fail++
            Write-Host "FAIL $name  count=$case : $($_.Exception.Message)"
        }
    }
}
exit $fail
