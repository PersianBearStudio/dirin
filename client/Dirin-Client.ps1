<#
.SYNOPSIS
    Dirin client: connects this Windows PC to a friend's home network.

.DESCRIPTION
    Paste a share code (D1-XXXX-XXXX-XXXX-XXXX) or a plain address
    (188.211.49.34 or 188.211.49.34:51820) and this script keeps the WireGuard
    tunnel pointed at the right place.

    If the friend's address changes, run it again with the new code: the
    tunnel is updated in place, nothing is reinstalled.

.PARAMETER Connect
    Share code or address to connect to.

.PARAMETER Status
    Show the current tunnel state and stop.

.PARAMETER Remove
    Remove the Dirin tunnel from this computer.

.EXAMPLE
    .\Dirin-Client.ps1 D1-9K2M-4QX7-RT3B-VN8W

.EXAMPLE
    .\Dirin-Client.ps1 188.211.49.34

.EXAMPLE
    .\Dirin-Client.ps1 -Status
#>

[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [string]$Connect,

    [switch]$Status,
    [switch]$Remove,
    [switch]$NoPause
)

$ErrorActionPreference = 'Stop'
$script:TunnelName = 'dirin'
$script:DirinDir = Join-Path $env:ProgramData 'Dirin'
$script:ConfPath = Join-Path $script:DirinDir "$($script:TunnelName).conf"
$script:RememberPath = Join-Path $script:DirinDir 'last-endpoint.txt'

try { [Console]::OutputEncoding = [Text.Encoding]::UTF8 } catch { }

# --------------------------------------------------------------------- output
function Say  ([string]$Text) { Write-Host "  $Text" }
function Ok   ([string]$Text) { Write-Host "  [ok] $Text"   -ForegroundColor Green }
function Warn ([string]$Text) { Write-Host "  [!]  $Text"   -ForegroundColor Yellow }
function Bad  ([string]$Text) { Write-Host "  [x]  $Text"   -ForegroundColor Red }
function Head ([string]$Text) { Write-Host ""; Write-Host " == $Text ==" -ForegroundColor Cyan }

function Get-ErrorText {
    param($ErrorRecord)
    if ($null -eq $ErrorRecord) { return 'unknown error' }
    if ($ErrorRecord -is [System.Management.Automation.ErrorRecord]) {
        $text = $ErrorRecord.Exception.Message
        if ($ErrorRecord.Exception -is [System.Management.Automation.RuntimeException] -and
            $ErrorRecord.Exception.ErrorRecord) {
            $text = $ErrorRecord.Exception.ErrorRecord.Exception.Message
        }
        return $text
    }
    return [string]$ErrorRecord
}

# ---------------------------------------------------------------- environment
function Test-Admin {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Get-WireGuardPaths {
    $candidates = @(
        (Join-Path $env:ProgramFiles 'WireGuard'),
        (Join-Path ${env:ProgramFiles(x86)} 'WireGuard')
    ) | Where-Object { $_ -and (Test-Path -LiteralPath $_) }

    foreach ($dir in $candidates) {
        $exe = Join-Path $dir 'wireguard.exe'
        $wg = Join-Path $dir 'wg.exe'
        if (Test-Path -LiteralPath $exe) {
            return [pscustomobject]@{ Dir = $dir; Exe = $exe; Wg = $wg }
        }
    }
    $cmd = Get-Command 'wireguard.exe' -ErrorAction SilentlyContinue
    if ($cmd) {
        return [pscustomobject]@{
            Dir = Split-Path $cmd.Source
            Exe = $cmd.Source
            Wg  = Join-Path (Split-Path $cmd.Source) 'wg.exe'
        }
    }
    return $null
}

function Install-WireGuard {
    Head 'نصب WireGuard'
    $winget = Get-Command 'winget.exe' -ErrorAction SilentlyContinue
    if ($winget) {
        Say 'در حال نصب با winget ...'
        & $winget.Source install --id WireGuard.WireGuard -e --accept-source-agreements --accept-package-agreements
        if ($LASTEXITCODE -eq 0) {
            $paths = Get-WireGuardPaths
            if ($paths) { return $paths }
        }
        Warn 'winget نتوانست نصب کند.'
    }
    Bad 'WireGuard نصب نیست.'
    Say 'از این نشانی نصبش کن و بعد دوباره این پنجره را باز کن:'
    Say 'https://www.wireguard.com/install/'
    return $null
}

# ---------------------------------------------------------------- share codes
$script:Base32 = '0123456789ABCDEFGHJKMNPQRSTVWXYZ'

function ConvertFrom-Base32 {
    param([string]$Text, [int]$ByteCount)

    $map = @{}
    for ($i = 0; $i -lt $script:Base32.Length; $i++) {
        $map[[string]$script:Base32[$i]] = $i
    }
    $map['O'] = 0
    $map['I'] = 1
    $map['L'] = 1

    $buffer = 0
    $bits = 0
    $bytes = New-Object 'System.Collections.Generic.List[byte]'
    foreach ($ch in $Text.ToUpperInvariant().ToCharArray()) {
        $key = [string]$ch
        if (-not $map.ContainsKey($key)) {
            throw "نویسه‌ی «$ch» در کد مجاز نیست."
        }
        $buffer = ($buffer -shl 5) -bor $map[$key]
        $bits += 5
        while ($bits -ge 8) {
            $bits -= 8
            $bytes.Add([byte](($buffer -shr $bits) -band 0xFF))
        }
    }
    if ($bytes.Count -ne $ByteCount) {
        throw "طول کد درست نیست."
    }
    return $bytes.ToArray()
}

function Get-MacKey {
    param([string]$HostPublicKey)
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        $payload = [Text.Encoding]::UTF8.GetBytes("dirin-share-v1|$HostPublicKey")
        return $sha.ComputeHash($payload)
    } finally {
        $sha.Dispose()
    }
}

function ConvertFrom-ShareCode {
    param([string]$Code, [string]$HostPublicKey)

    $clean = ($Code.ToUpperInvariant() -replace '[\s\-]', '')
    $clean = $clean -replace '[۰-۹]', { [string]([int][char]$_.Value - 0x06F0) }
    $clean = $clean -replace '[٠-٩]', { [string]([int][char]$_.Value - 0x0660) }
    $clean = $clean -replace '٪', ''

    if (-not $clean.StartsWith('D1')) { throw 'کد باید با D1 شروع شود.' }
    $payload = $clean.Substring(2)
    if ($payload.Length -ne 16) {
        throw "طول کد باید ۱۶ نویسه باشد (الان $($payload.Length) نویسه است)."
    }

    $data = ConvertFrom-Base32 -Text $payload -ByteCount 10
    $body = $data[0..5]
    $mac = $data[6..9]

    $hmac = New-Object Security.Cryptography.HMACSHA256 (,(Get-MacKey -HostPublicKey $HostPublicKey))
    try {
        $expected = $hmac.ComputeHash($body)
    } finally {
        $hmac.Dispose()
    }

    $diff = 0
    for ($i = 0; $i -lt 4; $i++) { $diff = $diff -bor ($expected[$i] -bxor $mac[$i]) }
    if ($diff -ne 0) {
        throw 'کد با این تونل هم‌خوان نیست: یا اشتباه تایپ شده یا مال سیستم دیگری است.'
    }

    $ip = '{0}.{1}.{2}.{3}' -f $body[0], $body[1], $body[2], $body[3]
    $port = ($body[4] -shl 8) -bor $body[5]
    return [pscustomobject]@{ Address = $ip; Port = [int]$port }
}

function Resolve-Target {
    param([string]$Text, [string]$HostPublicKey)

    $value = $Text.Trim()
    if (-not $value) { throw 'چیزی وارد نشده.' }

    $normalised = ($value.ToUpperInvariant() -replace '[\s\-]', '')
    if ($normalised.StartsWith('D1')) {
        return ConvertFrom-ShareCode -Code $value -HostPublicKey $HostPublicKey
    }

    $address = $null
    $port = $null
    if ($value -match '^(.+?):(\d{1,5})$') {
        $address = $Matches[1].Trim()
        $port = [int]$Matches[2]
    } else {
        $address = $value
    }
    $parsed = $null
    if (-not [Net.IPAddress]::TryParse($address, [ref]$parsed)) {
        throw 'یک کد D1-… یا آدرس IPv4 (مثل 188.211.49.34) وارد کن.'
    }
    if ($port -and ($port -lt 1 -or $port -gt 65535)) { throw 'پورت درست نیست.' }
    return [pscustomobject]@{ Address = $address; Port = $port }
}

# ------------------------------------------------------------------- the conf
function Read-DirinConf {
    param([string]$Path)

    $iface = @{}
    $peers = New-Object 'System.Collections.Generic.List[object]'
    $current = $null
    $section = ''

    foreach ($raw in [IO.File]::ReadAllLines($Path, [Text.Encoding]::UTF8)) {
        $line = $raw.Trim()
        if (-not $line -or $line.StartsWith('#')) { continue }
        if ($line -match '^\[\s*([A-Za-z]+)\s*\]$') {
            $section = $Matches[1].ToLowerInvariant()
            if ($section -eq 'peer') {
                $current = @{}
                $peers.Add($current)
            }
            continue
        }
        if ($line -match '^([^=]+)=(.*)$') {
            $key = $Matches[1].Trim()
            $val = $Matches[2].Trim()
            if ($section -eq 'interface') { $iface[$key] = $val }
            elseif ($section -eq 'peer' -and $current) { $current[$key] = $val }
        }
    }
    if ($peers.Count -eq 0) { throw 'فایل dirin.conf حاوی هیچ peer نیست.' }
    if (-not $iface.ContainsKey('PrivateKey')) { throw 'فایل dirin.conf کلید خصوصی ندارد.' }

    return [pscustomobject]@{
        Interface = $iface
        Peer      = $peers[0]
        Lines     = [IO.File]::ReadAllLines($Path, [Text.Encoding]::UTF8)
    }
}

function Set-EndpointInConf {
    param([string[]]$Lines, [string]$Endpoint)

    $section = ''
    $done = $false
    $out = New-Object 'System.Collections.Generic.List[string]'

    foreach ($raw in $Lines) {
        $line = $raw.Trim()
        if ($line -match '^\[\s*([A-Za-z]+)\s*\]$') {
            $section = $Matches[1].ToLowerInvariant()
            $out.Add($raw)
            continue
        }
        if ($section -eq 'peer' -and $line -match '^Endpoint\s*=') {
            $out.Add("Endpoint = $Endpoint")
            $done = $true
            continue
        }
        $out.Add($raw)
    }
    if (-not $done) {
        # Put it next to the peer's AllowedIPs, or at the end of the block.
        for ($i = $out.Count - 1; $i -ge 0; $i--) {
            if ($out[$i].Trim() -match '^AllowedIPs\s*=') {
                $out.Insert($i + 1, "Endpoint = $Endpoint")
                $done = $true
                break
            }
        }
        if (-not $done) { $out.Add("Endpoint = $Endpoint") }
    }
    return $out.ToArray()
}

function Write-SecureFile {
    param([string]$Path, [string]$Text)

    $dir = Split-Path -Parent $Path
    if (-not (Test-Path -LiteralPath $dir)) {
        New-Item -ItemType Directory -Path $dir -Force | Out-Null
    }
    $encoding = New-Object Text.UTF8Encoding($false)
    [IO.File]::WriteAllText($Path, $Text, $encoding)

    # Only administrators and the system account may read the private key.
    & icacls.exe $Path /inheritance:r /grant:r '*S-1-5-32-544:F' '*S-1-5-18:F' | Out-Null
}

# ----------------------------------------------------------------- the tunnel
function Get-TunnelService {
    param([string]$Name)
    Get-Service -Name "WireGuardTunnel`$$Name" -ErrorAction SilentlyContinue
}

function Get-PeerPublicKey {
    param($Conf)
    return [string]$Conf.Peer['PublicKey']
}

function Set-TunnelEndpoint {
    param($Paths, [string]$Name, [string]$Endpoint, [string]$PeerKey)

    & $Paths.Wg set $Name peer $PeerKey endpoint $Endpoint 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) {
        Warn "wg set نتیجه نداد (کد $LASTEXITCODE)؛ فایل کانفیگ به هر حال به‌روز شد."
    }
}

function Install-Tunnel {
    param($Paths, [string]$ConfPath)

    & $Paths.Exe /installtunnelservice $ConfPath
    if ($LASTEXITCODE -ne 0) {
        throw "نصب تونل ناموفق بود (کد $LASTEXITCODE). آیا WireGuard درست نصب شده؟"
    }
}

function Remove-Tunnel {
    param($Paths, [string]$Name)
    $service = Get-TunnelService -Name $Name
    if (-not $service) {
        Say 'تونل Dirin روی این سیستم نصب نیست.'
        return $false
    }
    & $Paths.Exe /uninstalltunnelservice $Name
    Start-Sleep -Seconds 1
    Ok 'تونل Dirin حذف شد.'
    return $true
}

function Get-Handshake {
    param($Paths, [string]$Name, [string]$PeerKey)

    if (-not (Test-Path -LiteralPath $Paths.Wg)) { return $null }
    $lines = & $Paths.Wg show $Name latest-handshakes 2>$null
    if (-not $lines) { return $null }
    foreach ($line in $lines) {
        $bits = ($line -split '\s+') | Where-Object { $_ }
        if ($bits.Count -eq 2 -and $bits[0] -eq $PeerKey) {
            return [int64]$bits[1]
        }
    }
    return $null
}

function Format-Ago {
    param($Timestamp)
    if (-not $Timestamp -or $Timestamp -le 0) { return 'هرگز' }
    $seconds = [int]([DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - $Timestamp)
    if ($seconds -lt 60)  { return "قبل: $seconds ثانیه" }
    if ($seconds -lt 3600) { return 'قبل: ' + [int]($seconds / 60) + ' دقیقه' }
    return 'قبل: ' + [int]($seconds / 3600) + ' ساعت'
}

function Show-Status {
    param($Paths, $Conf)

    Head 'وضعیت'

    if (-not $Paths) {
        Bad 'WireGuard نصب نیست.'
        return $false
    }

    $endpoint = [string]$Conf.Peer['Endpoint']
    $peerKey = Get-PeerPublicKey -Conf $Conf
    Say "مقصد:        $endpoint"
    Say "شبکه‌ی دوست: $($Conf.Peer['AllowedIPs'])"

    $service = Get-TunnelService -Name $script:TunnelName
    if (-not $service) {
        Bad 'تونل نصب نشده.'
        return $false
    }
    Say "سرویس:       $($service.Status)"

    $stamp = Get-Handshake -Paths $Paths -Name $script:TunnelName -PeerKey $peerKey
    $ago = Format-Ago -Timestamp $stamp
    if ($stamp -gt 0) {
        Ok "آخرین تبادل با دوست: $ago"
    } else {
        Warn 'هنوز هیچ تبادلی با دوست انجام نشده.'
    }

    $adapter = Get-NetAdapter -Name $script:TunnelName -ErrorAction SilentlyContinue
    if ($adapter) { Say "آداپتور:      $($adapter.Status)" }

    $address = [string]$Conf.Interface['Address']
    if ($address) {
        $ip = ($address -split '/')[0]
        $ping = Test-Connection -ComputerName $ip -Count 1 -Quiet -ErrorAction SilentlyContinue
        if ($ping) { Ok "پینگ به میزبان ($ip) جواب داد." }
        else { Warn "پینگ به میزبان ($ip) جواب نداد (شاید ICMP بسته باشد)." }
    }

    return ($service.Status -eq 'Running')
}

function Connect-Tunnel {
    param([string]$Target)

    Head 'اتصال'

    if (-not (Test-Path -LiteralPath $script:ConfPath)) {
        Bad "فایل کانفیگ پیدا نشد: $script:ConfPath"
        Say 'این اسکریپت باید کنار dirin.conf باشد. کل پوشه‌ی Dirin-Client را کپی کن.'
        return $false
    }

    $conf = Read-DirinConf -Path $script:ConfPath
    $hostKey = Get-PeerPublicKey -Conf $conf
    $defaultPort = 51820
    if ([string]$conf.Peer['Endpoint'] -match ':(\d+)$') { $defaultPort = [int]$Matches[1] }

    $resolved = Resolve-Target -Text $Target -HostPublicKey $hostKey
    $port = if ($resolved.Port) { $resolved.Port } else { $defaultPort }
    $endpoint = "$($resolved.Address):$port"

    Say "مقصد: $endpoint"
    $lines = Set-EndpointInConf -Lines $conf.Lines -Endpoint $endpoint
    Write-SecureFile -Path $script:ConfPath -Text (($lines -join "`r`n") + "`r`n")
    Ok 'کانفیگ با مقصد تازه نوشته شد.'

    $paths = Get-WireGuardPaths
    if (-not $paths) { $paths = Install-WireGuard }
    if (-not $paths) { return $false }

    $service = Get-TunnelService -Name $script:TunnelName
    if ($service) {
        Set-TunnelEndpoint -Paths $paths -Name $script:TunnelName -Endpoint $endpoint -PeerKey $hostKey
        Say 'راه‌اندازی دوباره‌ی تونل ...'
        try {
            Restart-Service -Name $service.Name -Force -ErrorAction Stop
        } catch {
            Warn ("راه‌اندازی دوباره نشد: " + (Get-ErrorText $_))
            & $paths.Exe /uninstalltunnelservice $script:TunnelName
            Install-Tunnel -Paths $paths -ConfPath $script:ConfPath
        }
    } else {
        Say 'نصب تونل روی ویندوز ...'
        Install-Tunnel -Paths $paths -ConfPath $script:ConfPath
    }

    # Give the tunnel a few seconds to complete its first handshake.
    Say 'منتظر اولین تبادل با میزبان ...'
    $stamp = 0
    for ($i = 0; $i -lt 20; $i++) {
        Start-Sleep -Milliseconds 700
        $stamp = Get-Handshake -Paths $paths -Name $script:TunnelName -PeerKey $hostKey
        if ($stamp -gt 0) { break }
    }

    if ($stamp -gt 0) {
        Ok 'متصل شد. تونل بالاست.'
        try {
            Set-Content -LiteralPath $script:RememberPath -Value $endpoint -Encoding ASCII
        } catch { }
    } else {
        Warn 'تونل بالا آمد ولی میزبان جواب نداد.'
        Say 'احتمال‌ها: پورت روی مودم خانه باز نشده، IP عوض شده، یا میزبان خاموش است.'
        Say 'بعد از رفع مشکل دوباره همین را با کد تازه اجرا کن.'
    }

    return ($stamp -gt 0)
}

# ----------------------------------------------------------------------- main
$exitCode = 0
try {
    if (-not (Test-Admin)) {
        Head 'دسترسی مدیر'
        Say 'برای ساخت تونل، این پنجره باید با دسترسی مدیر اجرا شود. بازش می‌کنم ...'
        $arguments = @(
            '-NoProfile',
            '-ExecutionPolicy', 'Bypass',
            '-File', ('"' + $PSCommandPath + '"')
        )
        if ($Connect)   { $arguments += @('-Connect', ('"' + $Connect + '"')) }
        if ($Status)    { $arguments += '-Status' }
        if ($Remove)    { $arguments += '-Remove' }
        $arguments += '-NoPause'

        try {
            Start-Process -FilePath 'powershell.exe' -Verb RunAs -ArgumentList $arguments -Wait
        } catch {
            Bad 'اجازه‌ی دسترسی مدیر داده نشد.'
            $exitCode = 1
        }
        exit $exitCode
    }

    Write-Host ''
    Write-Host '  Dirin — دسترسی به شبکه‌ی خانه‌ی دوستت' -ForegroundColor Cyan
    Write-Host '  -----------------------------------------' -ForegroundColor DarkCyan

    $paths = Get-WireGuardPaths

    if ($Remove) {
        if (-not $paths) { $paths = Get-WireGuardPaths }
        if ($paths) { Remove-Tunnel -Paths $paths -Name $script:TunnelName | Out-Null }
        else { Bad 'WireGuard نصب نیست؛ چیزی برای حذف نیست.' }
    }
    elseif ($Status) {
        if (Test-Path -LiteralPath $script:ConfPath) {
            Show-Status -Paths $paths -Conf (Read-DirinConf -Path $script:ConfPath) | Out-Null
        } else {
            Bad 'هنوز کانفیگی نصب نشده.'
            $exitCode = 1
        }
    }
    elseif ($Connect) {
        if (Connect-Tunnel -Target $Connect) { $exitCode = 0 } else { $exitCode = 2 }
    }
    else {
        Head 'اتصال'
        Say 'کد اشتراک یا آدرس میزبان را وارد کن:'
        $typed = Read-Host '  >'
        if (-not $typed) {
            Bad 'چیزی وارد نشد.'
            $exitCode = 1
        } elseif (Connect-Tunnel -Target $typed) {
            $exitCode = 0
        } else {
            $exitCode = 2
        }
    }
}
catch {
    Head 'خطا'
    Bad (Get-ErrorText $_)
    $exitCode = 1
}
finally {
    if (-not $NoPause -and $Host.Name -eq 'ConsoleHost') {
        Write-Host ''
        Write-Host '  برای بستن، Enter را بزن.' -ForegroundColor DarkGray
        try { Read-Host | Out-Null } catch { }
    }
}

exit $exitCode
