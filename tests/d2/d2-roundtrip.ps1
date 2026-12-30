#!/usr/bin/env pwsh
<#
.SYNOPSIS
    Check client/Dirin-Client.ps1 against the D2 fixtures.

.DESCRIPTION
    Loads only the pure functions and script constants from
    client/Dirin-Client.ps1 (the interactive main block never runs), then
    verifies every case in cases.json:

      * ConvertFrom-ProfileCode returns all nine profile fields exactly.
      * New-ProfileConfText matches the expected wg-quick text after
        replacing CRLF with LF.
      * A tampered code and an old D1 code are refused.

    Exit code 0 means every check passed; any failure exits non-zero.

.EXAMPLE
    pwsh tests/d2/d2-roundtrip.ps1
#>
param(
    [string]$ClientPath,
    [string]$CasesPath
)

$ErrorActionPreference = 'Stop'

$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$repo = Split-Path -Parent (Split-Path -Parent $here)
if (-not $ClientPath) { $ClientPath = Join-Path $repo 'client/Dirin-Client.ps1' }
if (-not $CasesPath)  { $CasesPath  = Join-Path $here 'cases.json' }

$temp = Join-Path ([IO.Path]::GetTempPath()) ('dirin-d2-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $temp -Force | Out-Null
try {
    # The client computes $script:DirinDir and $script:OutDir at load time.
    # On Linux these Windows variables are unset, so point them at a temp dir.
    $env:ProgramData = $temp
    $env:APPDATA = $temp
    $env:USERPROFILE = $temp

    $tokens = $null
    $parseErrors = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseFile(
        $ClientPath, [ref]$tokens, [ref]$parseErrors)
    if ($parseErrors.Count -gt 0) {
        throw "client script has parse errors: $($parseErrors[0].Message)"
    }

    $loaded = 0
    foreach ($statement in $ast.EndBlock.Statements) {
        if ($statement -is [System.Management.Automation.Language.FunctionDefinitionAst]) {
            . ([scriptblock]::Create($statement.Extent.Text))
            $loaded++
        } elseif ($statement -is [System.Management.Automation.Language.AssignmentStatementAst]) {
            $left = $statement.Left
            if ($left -is [System.Management.Automation.Language.VariableExpressionAst] -and
                $left.VariablePath.UserPath -like 'script:*') {
                . ([scriptblock]::Create($statement.Extent.Text))
            }
        }
    }
    foreach ($required in 'ConvertFrom-ProfileCode', 'New-ProfileConfText') {
        if (-not (Get-Command $required -ErrorAction SilentlyContinue)) {
            throw "client script does not define $required"
        }
    }

    $data = Get-Content -LiteralPath $CasesPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $failures = 0
    foreach ($case in $data.cases) {
        $problems = New-Object 'System.Collections.Generic.List[string]'
        try {
            $profile = ConvertFrom-ProfileCode -Code $case.code
            $checks = @(
                @{ Name = 'Endpoint';      Actual = $profile.Endpoint;      Expected = $case.endpoint },
                @{ Name = 'Port';          Actual = $profile.Port;          Expected = $case.port },
                @{ Name = 'Address';       Actual = $profile.Address;       Expected = $case.address },
                @{ Name = 'Mtu';           Actual = $profile.Mtu;           Expected = $case.mtu },
                @{ Name = 'HostPublicKey'; Actual = $profile.HostPublicKey; Expected = $case.host_public },
                @{ Name = 'PrivateKey';    Actual = $profile.PrivateKey;    Expected = $case.private },
                @{ Name = 'Lan';           Actual = $profile.Lan;           Expected = $case.lan },
                @{ Name = 'ShareLan';      Actual = $profile.ShareLan;      Expected = $case.share_lan },
                @{ Name = 'RouteAll';      Actual = $profile.RouteAll;      Expected = $case.route_all }
            )
            foreach ($check in $checks) {
                if ($check.Actual -ne $check.Expected) {
                    $problems.Add("$($check.Name): got [$($check.Actual)] want [$($check.Expected)]")
                }
            }
            $actualConf = (New-ProfileConfText -Profile $profile) -replace "`r`n", "`n"
            if ($actualConf -ne $case.conf) {
                $problems.Add('conf text differs')
            }
        } catch {
            $problems.Add("error: $($_.Exception.Message)")
        }
        if ($problems.Count -eq 0) {
            Write-Host "PASS $($case.sample_file)"
        } else {
            $failures++
            Write-Host "FAIL $($case.sample_file)"
            foreach ($problem in $problems) { Write-Host "     $problem" }
        }
    }

    $first = $data.cases[0]
    $tampered = $first.code.Substring(0, $first.code.Length - 2) + 'AA'
    $rejected = $false
    try { ConvertFrom-ProfileCode -Code $tampered | Out-Null } catch { $rejected = $true }
    if ($rejected) { Write-Host 'PASS tampered code rejected' }
    else { $failures++; Write-Host 'FAIL tampered code was accepted' }

    $legacyRejected = $false
    try { ConvertFrom-ProfileCode -Code 'D1-9K2M-4QX7-RT3B-VN8W' | Out-Null } catch { $legacyRejected = $true }
    if ($legacyRejected) { Write-Host 'PASS legacy D1 code rejected' }
    else { $failures++; Write-Host 'FAIL legacy D1 code was accepted' }

    if ($failures -gt 0) {
        Write-Host "$failures check(s) failed"
        exit 1
    }
    Write-Host "all $($data.cases.Count) D2 cases passed ($loaded functions loaded)"
    exit 0
} finally {
    Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
}
