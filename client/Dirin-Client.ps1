<#
.SYNOPSIS
    Dirin for Windows: host your network or join someone else's.

.DESCRIPTION
    Windows is not "the guest side" of Dirin. This script can do both jobs,
    because both are just WireGuard plus a few files:

    HOST  - share this PC's network with up to several people. Each person gets
            their own config; adding or removing one never touches the others.
    GUEST - join another person's network with a share code or a config file.

.PARAMETER HostTunnel
    Turn hosting on. With -Add "Name" it first creates a person to invite.
    The old -Host spelling never worked, because PowerShell already has a
    read-only automatic variable named $Host; -HostTunnel is its replacement.

.PARAMETER Stop
    Turn hosting off: the tunnel service is stopped and removed, so a config
    handed out earlier stops working immediately.

.PARAMETER Add
    Name of a new person to invite. Prints their code and where their file is.

.PARAMETER Remove
    Name (or part of it) of a person to remove.

.PARAMETER List
    Show the people who may connect, with their last handshake.

.PARAMETER Connect
    Join someone else's network: a D2- whole-profile code, an IPv4 address or
    a whole dirin.conf file path.

.PARAMETER Status
    Show what this PC is doing: hosting, guest, or nothing.

.PARAMETER Disconnect
    Stop the guest tunnel.

.EXAMPLE
    .\Dirin-Client.ps1 -HostTunnel -Add "Sara"

.EXAMPLE
    .\Dirin-Client.ps1 -List

.EXAMPLE
    .\Dirin-Client.ps1 -Stop

.EXAMPLE
    .\Dirin-Client.ps1 -Connect D2-...
#>

[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [string]$Connect,

    [switch]$HostTunnel,
    [switch]$Stop,
    [switch]$Status,
    [switch]$List,
    [switch]$Disconnect,
    [string]$Add,
    [string]$Remove,
    [int]$Port = 51820,
    [string]$Endpoint,
    [switch]$NoPause
)

$ErrorActionPreference = 'Stop'
$script:TunnelName = 'dirin'
$script:HostName = 'dirin-host'
$script:DirinDir = Join-Path $env:ProgramData 'Dirin'
$script:PeersDir = Join-Path $script:DirinDir 'peers'
$script:HostConf = Join-Path $script:DirinDir 'host.conf'
$script:StatePath = Join-Path $script:DirinDir 'state.json'
$script:OutDir = Join-Path $env:USERPROFILE 'Dirin'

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

function Get-WireGuardPathsOrInstall {
    $paths = Get-WireGuardPaths
    if ($paths) { return $paths }
    return (Install-WireGuard)
}

# ------------------------------------------------------------------ state file
function Read-State {
    if (-not (Test-Path -LiteralPath $script:StatePath)) {
        return [pscustomobject]@{
            host_private = ''
            host_public  = ''
            peers        = @()
            endpoint     = ''
        }
    }
    $data = Get-Content -LiteralPath $script:StatePath -Raw | ConvertFrom-Json
    if (-not $data.peers) { $data | Add-Member -NotePropertyName peers -NotePropertyValue @() -Force }
    return $data
}

function Write-State {
    param($State)
    if (-not (Test-Path -LiteralPath $script:DirinDir)) {
        New-Item -ItemType Directory -Path $script:DirinDir -Force | Out-Null
    }
    $json = $State | ConvertTo-Json -Depth 6
    Write-SecureFile -Path $script:StatePath -Text $json
}

function New-KeyPair {
    param($Paths)
    $private = (& $Paths.Wg genkey).Trim()
    if (-not $private) { throw 'تولید کلید ممکن نشد.' }
    $public = ($private | & $Paths.Wg pubkey).Trim()
    return [pscustomobject]@{ Private = $private; Public = $public }
}

function Get-ConfigNetwork {
    param([string]$ConfPath)
    $text = [IO.File]::ReadAllText($ConfPath)
    $address = [regex]::Match($text, '(?m)^\s*Address\s*=\s*([0-9.]+)/(\d+)')
    if (-not $address.Success) { return [pscustomobject]@{ Prefix = 24; HostIp = '10.8.0.1' } }
    $bytes = $address.Groups[1].Value.Split('.')
    $prefix = [int]$address.Groups[2].Value
    return [pscustomobject]@{
        Base    = ('{0}.{1}.{2}' -f $bytes[0], $bytes[1], $bytes[2])
        Prefix  = $prefix
        HostIp  = ('{0}.{1}.{2}.1' -f $bytes[0], $bytes[1], $bytes[2])
    }
}

function Get-NextPeerAddress {
    param($State, $Network)
    $used = @{}
    foreach ($peer in $State.peers) {
        if ($peer.ip) { $used[$peer.ip] = $true }
    }
    for ($i = 2; $i -lt 250; $i++) {
        $candidate = '{0}.{1}' -f $Network.Base, $i
        if (-not $used.ContainsKey($candidate)) { return $candidate }
    }
    throw 'شبکهٔ تونل پر شده است.'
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

    $value = [System.Numerics.BigInteger]::Zero
    foreach ($ch in $Text.ToUpperInvariant().ToCharArray()) {
        $key = [string]$ch
        if (-not $map.ContainsKey($key)) {
            throw "نویسهٔ «$ch» در کد مجاز نیست."
        }
        $value = ($value -shl 5) -bor [System.Numerics.BigInteger]$map[$key]
    }

    # Base32 pads with zero bits at the front, e.g. 91 bytes use 146 characters.
    $pad = ($Text.Length * 5) - ($ByteCount * 8)
    if ($pad -lt 0 -or $pad -gt 4) {
        throw 'طول کد درست نیست.'
    }
    if ($pad -gt 0) {
        $mask = ([System.Numerics.BigInteger]::One -shl ($ByteCount * 8)) - [System.Numerics.BigInteger]::One
        $value = $value -band $mask
    }

    $raw = $value.ToByteArray()
    $bytes = New-Object 'System.Collections.Generic.List[byte]'
    for ($i = 0; $i -lt $ByteCount; $i++) {
        if ($i -lt $raw.Length) { $bytes.Add($raw[$i]) } else { $bytes.Add([byte]0) }
    }
    $result = $bytes.ToArray()
    [Array]::Reverse($result)
    return $result
}

function ConvertTo-Base32 {
    param([byte[]]$Bytes)
    $buffer = [System.Numerics.BigInteger]::Zero
    foreach ($b in $Bytes) {
        $buffer = ($buffer -shl 8) -bor [System.Numerics.BigInteger]$b
    }
    $chars = New-Object 'System.Collections.Generic.List[char]'
    $alphabet = $script:Base32.ToCharArray()
    for ($i = 0; $i -lt [int][Math]::Ceiling($Bytes.Length * 8 / 5.0); $i++) {
        $index = [int]($buffer -band 31)
        $chars.Insert(0, $alphabet[$index])
        $buffer = $buffer -shr 5
    }
    return (-join $chars)
}

function ConvertTo-PlainCode {
    param([string]$Code)

    # Upper case, Latin digits, and none of the decoration people paste in.
    $clean = $Code.ToUpperInvariant()
    $clean = $clean -replace '[۰-۹]', { [string]([int][char]$_.Value - 0x06F0) }
    $clean = $clean -replace '[٠-٩]', { [string]([int][char]$_.Value - 0x0660) }
    $clean = $clean -replace '٪', ''
    $clean = $clean -replace '[\s\-]', ''
    return $clean
}

function Get-Ipv4NetworkText {
    param([byte[]]$Bytes, [int]$Prefix)

    # Mask the four bytes down to the network, so 192.168.1.37/24 prints as 192.168.1.0/24.
    $value = ([long]$Bytes[0] -shl 24) -bor ([long]$Bytes[1] -shl 16) -bor ([long]$Bytes[2] -shl 8) -bor [long]$Bytes[3]
    $mask = ([long]4294967295 -shl (32 - $Prefix)) -band [long]4294967295
    if ($Prefix -eq 0) { $mask = 0 }
    $net = $value -band $mask
    return ('{0}.{1}.{2}.{3}/{4}' -f (($net -shr 24) -band 0xFF), (($net -shr 16) -band 0xFF), (($net -shr 8) -band 0xFF), ($net -band 0xFF), $Prefix)
}

function Get-ProfileAllowedIps {
    param($Profile)

    if ($Profile.RouteAll) { return '0.0.0.0/0' }
    $parts = $Profile.Address.Split('/')
    $bytes = ([Net.IPAddress]::Parse($parts[0])).GetAddressBytes()
    $items = New-Object 'System.Collections.Generic.List[string]'
    $items.Add((Get-Ipv4NetworkText -Bytes $bytes -Prefix ([int]$parts[1])))
    if ($Profile.ShareLan -and $Profile.Lan -and -not $items.Contains($Profile.Lan)) {
        $items.Add($Profile.Lan)
    }
    return ($items -join ', ')
}

function ConvertFrom-ProfileCode {
    param([string]$Code)

    # A D2 code carries the whole profile: endpoint, both keys, address, MTU and routes.
    $clean = ConvertTo-PlainCode -Code $Code
    if (-not $clean.StartsWith('D2')) { throw 'این کد کامل پروفایل نیست.' }
    $payload = $clean.Substring(2)
    if ($payload.Length -ne 146) {
        throw "کد کامل نیست: باید ۱۴۶ نویسه باشد (الان $($payload.Length) نویسه است). کل کد را یک‌جا کپی کن."
    }

    $data = ConvertFrom-Base32 -Text $payload -ByteCount 91
    $body = [byte[]]$data[0..85]
    $mac = [byte[]]$data[86..90]

    if ($body[0] -ne 0x44 -or $body[1] -ne 2) {
        throw 'این کد با نسخهٔ دیگری از دیرین ساخته شده است.'
    }

    # The profile code is signed with the raw host public key.
    $hostRaw = [byte[]]$body[15..46]
    $hmac = New-Object Security.Cryptography.HMACSHA256 (,$hostRaw)
    try { $expected = $hmac.ComputeHash($body) } finally { $hmac.Dispose() }
    $diff = 0
    for ($i = 0; $i -lt 5; $i++) { $diff = $diff -bor ($expected[$i] -bxor $mac[$i]) }
    if ($diff -ne 0) {
        throw 'کد نمی‌خواند: یا اشتباه تایپ شده یا مال سیستم دیگری است.'
    }

    $endpoint = '{0}.{1}.{2}.{3}' -f $body[2], $body[3], $body[4], $body[5]
    $port = ([int]$body[6] -shl 8) -bor [int]$body[7]
    $address = '{0}.{1}.{2}.{3}/{4}' -f $body[8], $body[9], $body[10], $body[11], $body[12]
    $mtu = ([int]$body[13] -shl 8) -bor [int]$body[14]
    if ($mtu -lt 1280) { $mtu = 1380 }

    $lan = ''
    $lanPrefix = [int]$body[83]
    if ($lanPrefix -gt 0) {
        $lan = Get-Ipv4NetworkText -Bytes ([byte[]]$body[79..82]) -Prefix $lanPrefix
    }
    $flags = [int]$body[84]

    return [pscustomobject]@{
        Endpoint      = $endpoint
        Port          = [int]$port
        Address       = $address
        Mtu           = [int]$mtu
        HostPublicKey = [Convert]::ToBase64String($hostRaw)
        PrivateKey    = [Convert]::ToBase64String([byte[]]$body[47..78])
        Lan           = $lan
        ShareLan      = (($flags -band 1) -ne 0)
        RouteAll      = (($flags -band 2) -ne 0)
    }
}

function New-ProfileConfText {
    param($Profile)

    # Same layout the Linux guest writes, so both sides read the same file.
    $parts = $Profile.Address.Split('/')
    $bytes = ([Net.IPAddress]::Parse($parts[0])).GetAddressBytes()
    $networkText = Get-Ipv4NetworkText -Bytes $bytes -Prefix ([int]$parts[1])
    $base = $networkText.Split('/')[0]
    $prefix = [int]$parts[1]
    $value = ([long]$bytes[0] -shl 24) -bor ([long]$bytes[1] -shl 16) -bor ([long]$bytes[2] -shl 8) -bor [long]$bytes[3]
    $mask = ([long]4294967295 -shl (32 - $prefix)) -band [long]4294967295
    if ($prefix -eq 0) { $mask = 0 }
    $hostValue = (($value -band $mask) + 1)
    $hostIp = '{0}.{1}.{2}.{3}' -f (($hostValue -shr 24) -band 0xFF), (($hostValue -shr 16) -band 0xFF), (($hostValue -shr 8) -band 0xFF), ($hostValue -band 0xFF)

    $lines = @(
        '[Interface]',
        '# Dirin: built from a code, no file needed',
        "PrivateKey = $($Profile.PrivateKey)",
        "Address = $($Profile.Address)",
        "MTU = $($Profile.Mtu)",
        '',
        '[Peer]',
        "# Dirin host $hostIp",
        "PublicKey = $($Profile.HostPublicKey)",
        "Endpoint = $($Profile.Endpoint):$($Profile.Port)",
        "AllowedIPs = $(Get-ProfileAllowedIps -Profile $Profile)",
        'PersistentKeepalive = 25'
    )
    return (($lines -join "`r`n") + "`r`n")
}

function New-ProfileCode {
    param(
        [string]$Endpoint,
        [int]$Port,
        [string]$Address,
        [int]$Mtu,
        [string]$HostPublicKey,
        [string]$PrivateKey,
        [string]$Lan = '',
        [bool]$ShareLan = $false,
        [bool]$RouteAll = $false
    )

    # Builds the D2 code the host hands out; the byte layout must match sharecode.py.
    $addressBytes = $null
    if (-not [Net.IPAddress]::TryParse($Endpoint, [ref]$addressBytes)) {
        throw 'آدرس عمومی معتبر نیست.'
    }
    if ($addressBytes.AddressFamily -ne [Net.Sockets.AddressFamily]::InterNetwork) {
        throw 'فقط IPv4 پشتیبانی می‌شود.'
    }
    if ($Port -lt 1 -or $Port -gt 65535) { throw 'پورت درست نیست.' }

    $iface = $Address.Split('/')
    $ifaceBytes = $null
    if ($iface.Count -ne 2 -or -not [Net.IPAddress]::TryParse($iface[0], [ref]$ifaceBytes)) {
        throw 'آدرس تونل معتبر نیست.'
    }
    $prefix = [int]$iface[1]
    if ($prefix -lt 0 -or $prefix -gt 32) { throw 'طول پیشوند آدرس تونل درست نیست.' }

    $hostRaw = [Convert]::FromBase64String($HostPublicKey)
    $privateRaw = [Convert]::FromBase64String($PrivateKey)
    if ($hostRaw.Length -ne 32 -or $privateRaw.Length -ne 32) { throw 'کلید وایرف‌گارد درست نیست.' }

    $lanBytes = [byte[]]@(0, 0, 0, 0)
    $lanPrefix = 0
    if ($ShareLan -and $Lan) {
        $lanParts = $Lan.Split('/')
        $parsedLan = $null
        if ($lanParts.Count -eq 2 -and [Net.IPAddress]::TryParse($lanParts[0], [ref]$parsedLan)) {
            $raw = $parsedLan.GetAddressBytes()
            $lanPrefix = [int]$lanParts[1]
            $mask = ([long]4294967295 -shl (32 - $lanPrefix)) -band [long]4294967295
            if ($lanPrefix -eq 0) { $mask = 0 }
            $value = ([long]$raw[0] -shl 24) -bor ([long]$raw[1] -shl 16) -bor ([long]$raw[2] -shl 8) -bor [long]$raw[3]
            $net = $value -band $mask
            $lanBytes = [byte[]]@((($net -shr 24) -band 0xFF), (($net -shr 16) -band 0xFF), (($net -shr 8) -band 0xFF), ($net -band 0xFF))
        }
    }
    $flags = 0
    if ($ShareLan) { $flags = $flags -bor 1 }
    if ($RouteAll) { $flags = $flags -bor 2 }

    $body = New-Object 'System.Collections.Generic.List[byte]'
    $body.Add([byte]0x44)
    $body.Add([byte]2)
    $body.AddRange($addressBytes.GetAddressBytes())
    $body.Add([byte](($Port -shr 8) -band 0xFF))
    $body.Add([byte]($Port -band 0xFF))
    $body.AddRange($ifaceBytes.GetAddressBytes())
    $body.Add([byte]$prefix)
    $body.Add([byte](($Mtu -shr 8) -band 0xFF))
    $body.Add([byte]($Mtu -band 0xFF))
    $body.AddRange($hostRaw)
    $body.AddRange($privateRaw)
    $body.AddRange($lanBytes)
    $body.Add([byte]$lanPrefix)
    $body.Add([byte]$flags)
    $body.Add([byte]0)

    if ($body.Count -ne 86) { throw 'ساخت کد انجام نشد.' }

    $hmac = New-Object Security.Cryptography.HMACSHA256 (,$hostRaw)
    try { $digest = $hmac.ComputeHash($body.ToArray()) } finally { $hmac.Dispose() }

    $all = New-Object 'System.Collections.Generic.List[byte]'
    $all.AddRange($body.ToArray())
    $all.AddRange([byte[]]$digest[0..4])
    return 'D2' + (ConvertTo-Base32 -Bytes $all.ToArray())
}

function Resolve-Target {
    param([string]$Text, [string]$HostPublicKey, [int]$Peers = 0)

    $value = $Text.Trim()
    if (-not $value) { throw 'چیزی وارد نشده.' }

    $normalised = ($value.ToUpperInvariant() -replace '[\s\-]', '')
    if ($normalised.StartsWith('D1')) {
        throw 'کدهای قدیمی D1 دیگر پذیرفته نمی‌شوند. از دوستت یک کد تازه D2-… بگیر.'
    }
    if ($normalised.StartsWith('D2')) {
        return ConvertFrom-ProfileCode -Code $value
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
        throw 'یک کد D2-… یا آدرس IPv4 (مثل 188.211.49.34) وارد کن.'
    }
    if ($port -and ($port -lt 1 -or $port -gt 65535)) { throw 'پورت درست نیست.' }
    return [pscustomobject]@{ Address = $address; Port = $port; Peers = $Peers }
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
    if ($peers.Count -eq 0) { throw 'این فایل هیچ peer ندارد.' }
    if (-not $iface.ContainsKey('PrivateKey')) { throw 'این فایل کلید خصوصی ندارد.' }

    return [pscustomobject]@{
        Interface = $iface
        Peers     = $peers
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
    if (-not $service) { return $false }
    & $Paths.Exe /uninstalltunnelservice $Name
    Start-Sleep -Seconds 1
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
    if ($seconds -lt 0) { $seconds = 0 }
    if ($seconds -lt 60)  { return "قبل: $seconds ثانیه" }
    if ($seconds -lt 3600) { return 'قبل: ' + [int]($seconds / 60) + ' دقیقه' }
    return 'قبل: ' + [int]($seconds / 3600) + ' ساعت'
}

function Resolve-PublicAddress {
    param([string]$Override)
    if ($Override) { return $Override }
    $services = @(
        'https://icanhazip.com',
        'https://checkip.amazonaws.com',
        'https://api.ipify.org'
    )
    foreach ($url in $services) {
        try {
            $value = (Invoke-RestMethod -Uri $url -TimeoutSec 8).ToString().Trim()
            if ($value -match '^\d{1,3}(\.\d{1,3}){3}$') { return $value }
        } catch { }
    }
    return ''
}

# ---------------------------------------------------------------------- host
function Write-HostConfig {
    param($State, [string]$Interface, [int]$Port, [int]$Mtu)

    $lines = New-Object 'System.Collections.Generic.List[string]'
    $lines.Add('[Interface]')
    $lines.Add('# Managed by Dirin. Local edits are overwritten.')
    $lines.Add("Address = $Interface")
    $lines.Add("ListenPort = $Port")
    $lines.Add("MTU = $Mtu")
    $lines.Add("PrivateKey = $($State.host_private)")
    foreach ($peer in $State.peers) {
        if ($peer.enabled -eq $false) { continue }
        $lines.Add('')
        $lines.Add('[Peer]')
        $lines.Add("# $($peer.name) ($($peer.ip))")
        $lines.Add("PublicKey = $($peer.public)")
        $lines.Add("AllowedIPs = $($peer.ip)/32")
        $lines.Add('PersistentKeepalive = 25')
    }
    Write-SecureFile -Path $script:HostConf -Text (($lines -join "`r`n") + "`r`n")
}

function New-HostState {
    param($Paths)
    $keys = New-KeyPair -Paths $Paths
    $state = [pscustomobject]@{
        host_private = $keys.Private
        host_public  = $keys.Public
        peers        = @()
        endpoint     = ''
    }
    return $state
}

function Add-Person {
    param([string]$Name)

    $paths = Get-WireGuardPathsOrInstall
    if (-not $paths) { return $false }

    $state = Read-State
    if (-not $state.host_private) {
        Head 'ساخت هویت میزبان'
        $state = New-HostState -Paths $paths
        Ok 'کلیدهای میزبان ساخته شد.'
    }

    $network = [pscustomobject]@{ Base = '10.8.0'; Prefix = 24; HostIp = '10.8.0.1' }
    $ip = Get-NextPeerAddress -State $state -Network $network
    $keys = New-KeyPair -Paths $paths

    $peer = [pscustomobject]@{
        id      = [guid]::NewGuid().ToString('N').Substring(0, 12)
        name    = $Name
        private = $keys.Private
        public  = $keys.Public
        ip      = $ip
        enabled = $true
        created = [int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    }
    $state.peers = @($state.peers) + $peer
    Write-State -State $state

    Ok "$Name اضافه شد با آدرس $ip."
    Say "برای فرستادن فایلش، از منوی -List یا بعد از روشن کردن میزبانی، بسته‌اش ساخته می‌شود."
    return $true
}

function Remove-Person {
    param([string]$Match)

    $state = Read-State
    $target = @($state.peers | Where-Object { $_.name -eq $Match })
    if ($target.Count -eq 0) {
        $target = @($state.peers | Where-Object { $_.name -like "*$Match*" })
    }
    if ($target.Count -eq 0) {
        Bad "کسی با نام «$Match» پیدا نشد."
        return $false
    }
    if ($target.Count -gt 1) {
        Bad "چند نفر با این نام پیدا شدند؛ نام کامل را بنویس."
        return $false
    }
    $keep = @($state.peers | Where-Object { $_.id -ne $target[0].id })
    $state.peers = $keep
    Write-State -State $state
    Ok "$($target[0].name) حذف شد؛ کانفیگش دیگر کار نمی‌کند."
    return $true
}

function Show-People {
    param($Paths)

    $state = Read-State
    Head 'افرادی که می‌توانند وصل شوند'
    if (-not $state.peers -or $state.peers.Count -eq 0) {
        Say 'هنوز کسی اضافه نشده. با -HostTunnel -Add "نام" اضافه کن.'
        return
    }
    foreach ($peer in $state.peers) {
        $ago = $null
        if ($Paths) {
            $stamp = Get-Handshake -Paths $Paths -Name $script:HostName -PeerKey $peer.public
            if ($stamp -gt 0) {
                $delta = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - $stamp
                $ago = if ($delta -lt 180) { 'آنلاین' } else { "آخرین اتصال: $([int]($delta / 60)) دقیقه پیش" }
            }
        }
        $flag = if ($peer.enabled -eq $false) { ' (غیرفعال)' } else { '' }
        $when = if ($ago) { $ago } else { 'هرگز وصل نشده' }
        Say ("{0,-14} {1,-14} {2}{3}" -f $peer.name, $peer.ip, $when, $flag)
    }
}

function Get-BundleFiles {
    param($State, [string]$Endpoint)

    if (-not (Test-Path -LiteralPath $script:OutDir)) {
        New-Item -ItemType Directory -Path $script:OutDir -Force | Out-Null
    }
    $written = New-Object 'System.Collections.Generic.List[string]'

    foreach ($peer in $State.peers) {
        if ($peer.enabled -eq $false) { continue }
        $safe = ($peer.name -replace '[^\w\-]', '_')
        $profile = New-ProfileCode -Endpoint $Endpoint -Port $Port `
            -Address "$($peer.ip)/24" -Mtu 1380 `
            -HostPublicKey $State.host_public -PrivateKey $peer.private `
            -Lan ([string]$State.lan) -ShareLan ([bool]$State.share_lan) `
            -RouteAll ([bool]$State.route_all)

        $confPath = Join-Path $script:OutDir "$safe-dirin.conf"
        Write-SecureFile -Path $confPath -Text (New-ProfileConfText -Profile $profile)
        $written.Add($confPath)

        # The code is enough by itself; the conf file is there for people who want one.
        $codePath = Join-Path $script:OutDir "$safe-share-code.txt"
        $encoding = New-Object Text.UTF8Encoding($false)
        [IO.File]::WriteAllText($codePath, $profile, $encoding)
        $written.Add($codePath)
    }
    return $written
}

function Start-Hosting {
    param([string]$EndpointOverride)

    Head 'روشن کردن میزبانی'

    $paths = Get-WireGuardPathsOrInstall
    if (-not $paths) { return $false }

    $state = Read-State
    if (-not $state.host_private) {
        $state = New-HostState -Paths $paths
        Write-State -State $state
        Ok 'کلیدهای میزبان ساخته شد.'
    }
    $active = @($state.peers | Where-Object { $_.enabled -ne $false })
    if ($active.Count -eq 0) {
        Bad 'اول با -Add "نام" حداقل یک نفر اضافه کن.'
        return $false
    }

    $endpoint = Resolve-PublicAddress -Override $EndpointOverride
    if (-not $endpoint) {
        Bad 'آدرس عمومی اینترنت پیدا نشد.'
        Say 'اگر پشت مودم هستی، آدرس عمومی را با -Endpoint دستی بده.'
        return $false
    }
    $state.endpoint = $endpoint
    Write-State -State $state

    Write-HostConfig -State $state -Interface '10.8.0.1/24' -Port $Port -Mtu 1380
    Ok "کانفیگ میزبان نوشته شد با $active.Count نفر."

    $service = Get-TunnelService -Name $script:HostName
    if ($service) {
        try { Restart-Service -Name $service.Name -Force -ErrorAction Stop }
        catch {
            Remove-Tunnel -Paths $paths -Name $script:HostName | Out-Null
            Install-Tunnel -Paths $paths -ConfPath $script:HostConf
        }
    } else {
        Install-Tunnel -Paths $paths -ConfPath $script:HostConf
    }

    # Every person gets their own D2 code below; there is no shared code any more.
    Say "آدرس عمومی: $endpoint"
    Say 'هر نفر کد و فایل خودش را دارد؛ کد یکی برای دیگری کار نمی‌کند.'

    $files = Get-BundleFiles -State $state -Endpoint $endpoint
    Ok "بسته‌ها آماده شدند در $script:OutDir"
    foreach ($file in $files) { Say $file }
    Say 'فایل هر نفر را جدا برای خودش بفرست؛ کسی نباید فایل دیگری را بگیرد.'
    return $true
}

function Stop-Hosting {
    Head 'خاموش کردن میزبانی'
    $paths = Get-WireGuardPaths
    if (-not $paths) { Bad 'WireGuard نصب نیست.'; return $false }
    $removed = Remove-Tunnel -Paths $paths -Name $script:HostName
    if ($removed) {
        Ok 'میزبانی خاموش شد. حالا هیچ‌کس با کانفیگ قبلی نمی‌تواند وصل شود.'
    } else {
        Warn 'میزبانی از قبل خاموش بود.'
    }
    return $removed
}

# --------------------------------------------------------------------- guest
function Connect-Tunnel {
    param([string]$Target)

    Head 'اتصال به شبکهٔ دیگران'

    $state = Read-State
    $confPath = Join-Path $script:DirinDir "$($script:TunnelName).conf"

    $hostKey = ''
    $freshProfile = $null
    if ($Target -and (Test-Path -LiteralPath $Target) -and $Target.ToLower().EndsWith('.conf')) {
        Copy-Item -LiteralPath $Target -Destination $confPath -Force
        & icacls.exe $confPath /inheritance:r /grant:r '*S-1-5-32-544:F' '*S-1-5-18:F' | Out-Null
        Say "فایل کانفیگ نصب شد: $Target"
    } elseif ($Target -and $Target.Trim().ToUpperInvariant().StartsWith('D2')) {
        # A whole-profile code needs no existing file: the code itself builds the config.
        try {
            $freshProfile = ConvertFrom-ProfileCode -Code $Target
        } catch {
            Bad (Get-ErrorText $_)
            return $false
        }
        Write-SecureFile -Path $confPath -Text (New-ProfileConfText -Profile $freshProfile)
        Say "پروفایل از کد ساخته شد: $($freshProfile.Endpoint):$($freshProfile.Port)"
    } elseif (-not (Test-Path -LiteralPath $confPath)) {
        Bad 'هیچ فایل کانفیگی نیست.'
        Say 'یک فایل dirin.conf کنار این اسکریپت بگذار یا مسیرش را بده.'
        return $false
    }

    $conf = Read-DirinConf -Path $confPath
    $hostKey = [string]$conf.Peers[0]['PublicKey']
    $defaultPort = 51820
    if ([string]$conf.Peers[0]['Endpoint'] -match ':(\d+)$') { $defaultPort = [int]$Matches[1] }

    if ($Target -and -not (Test-Path -LiteralPath $Target)) {
        $state = Read-State
        $peers = @($state.peers).Count
        $resolved = Resolve-Target -Text $Target -HostPublicKey $hostKey -Peers $peers
        $port = if ($resolved.Port) { $resolved.Port } else { $defaultPort }
        $endpoint = "$($resolved.Address):$port"
        Say "مقصد: $endpoint"
        $lines = Set-EndpointInConf -Lines $conf.Lines -Endpoint $endpoint
        Write-SecureFile -Path $confPath -Text (($lines -join "`r`n") + "`r`n")
        Ok 'کانفیگ با مقصد تازه نوشته شد.'
        $conf = Read-DirinConf -Path $confPath
        $hostKey = [string]$conf.Peers[0]['PublicKey']
    }

    $paths = Get-WireGuardPathsOrInstall
    if (-not $paths) { return $false }

    $service = Get-TunnelService -Name $script:TunnelName
    if ($service) {
        Remove-Tunnel -Paths $paths -Name $script:TunnelName | Out-Null
    }
    Say 'نصب تونل روی ویندوز ...'
    Install-Tunnel -Paths $paths -ConfPath $confPath

    Say 'منتظر اولین تبادل با میزبان ...'
    $stamp = 0
    for ($i = 0; $i -lt 20; $i++) {
        Start-Sleep -Milliseconds 700
        $stamp = Get-Handshake -Paths $paths -Name $script:TunnelName -PeerKey $hostKey
        if ($stamp -gt 0) { break }
    }
    if ($stamp -gt 0) {
        Ok 'متصل شد. تونل بالاست.'
    } else {
        Warn 'تونل بالا آمد ولی میزبان جواب نداد.'
        Say 'احتمال‌ها: پورت روی مودم خانه باز نشده، IP عوض شده، یا میزبان خاموش است.'
    }
    return ($stamp -gt 0)
}

function Show-Status {
    param($Paths)

    Head 'وضعیت'

    $hostService = if ($Paths) { Get-TunnelService -Name $script:HostName } else { $null }
    $guestService = if ($Paths) { Get-TunnelService -Name $script:TunnelName } else { $null }

    if ($hostService) {
        Ok "میزبانی: روشن ($($hostService.Status))"
        $state = Read-State
        $active = @($state.peers | Where-Object { $_.enabled -ne $false })
        Say "  افراد فعال: $($active.Count)"
        if ($state.endpoint) { Say "  آدرس عمومی: $($state.endpoint):$Port" }
    } else {
        Say 'میزبانی: خاموش'
    }

    if ($guestService) {
        Ok "مهمان: وصل ($($guestService.Status))"
        $conf = Join-Path $script:DirinDir "$($script:TunnelName).conf"
        if (Test-Path -LiteralPath $conf) {
            $parsed = Read-DirinConf -Path $conf
            Say "  مقصد: $($parsed.Peers[0]['Endpoint'])"
            $stamp = Get-Handshake -Paths $Paths -Name $script:TunnelName -PeerKey $parsed.Peers[0]['PublicKey']
            if ($stamp -gt 0) { Ok "  آخرین تبادل: $(Format-Ago -Timestamp $stamp)" }
            else { Warn '  هنوز تبادلی انجام نشده.' }
        }
    } else {
        Say 'مهمان: قطع'
    }

    if (-not $hostService -and -not $guestService) {
        Warn 'دیرین روی این کامپیوتر کاری انجام نمی‌دهد. با -HostTunnel یا -Connect شروع کن.'
    }
}

# ----------------------------------------------------------------------- main
$exitCode = 0
try {
    $needsAdmin = $HostTunnel -or $Stop -or $Add -or $Remove -or $Connect -or $Disconnect -or
        ($Status -and -not (Test-Admin))
    if ($needsAdmin -and -not (Test-Admin)) {
        Head 'دسترسی مدیر'
        Say 'برای ساخت تونل، این پنجره باید با دسترسی مدیر اجرا شود. بازش می‌کنم ...'
        $arguments = @(
            '-NoProfile',
            '-ExecutionPolicy', 'Bypass',
            '-File', ('"' + $PSCommandPath + '"')
        )
        if ($Connect) { $arguments += @('-Connect', ('"' + $Connect + '"')) }
        if ($HostTunnel) { $arguments += '-HostTunnel' }
        if ($Stop)    { $arguments += '-Stop' }
        if ($Status)  { $arguments += '-Status' }
        if ($List)    { $arguments += '-List' }
        if ($Disconnect) { $arguments += '-Disconnect' }
        if ($Add)     { $arguments += @('-Add', ('"' + $Add + '"')) }
        if ($Remove)  { $arguments += @('-Remove', ('"' + $Remove + '"')) }
        if ($Endpoint) { $arguments += @('-Endpoint', $Endpoint) }
        if ($PSBoundParameters.ContainsKey('Port')) { $arguments += @('-Port', $Port) }
        $arguments += '-NoPause'

        try {
            Start-Process -FilePath 'powershell.exe' -Verb RunAs -ArgumentList $arguments -Wait
        } catch {
            Bad 'اجازهٔ دسترسی مدیر داده نشد.'
            $exitCode = 1
        }
        exit $exitCode
    }

    Write-Host ''
    Write-Host '  Dirin — شبکهٔ خودت، از هر جا' -ForegroundColor Cyan
    Write-Host '  ------------------------------' -ForegroundColor DarkCyan

    $paths = Get-WireGuardPaths

    switch ($true) {
        { $Add }        { if (Add-Person -Name $Add) { $exitCode = 0 } else { $exitCode = 1 }; break }
        { $Remove }     { if (Remove-Person -Match $Remove) { $exitCode = 0 } else { $exitCode = 1 }; break }
        { $List }       { Show-People -Paths $paths; break }
        { $Stop }       { if (Stop-Hosting) { $exitCode = 0 } else { $exitCode = 1 }; break }
        { $Disconnect } {
            if ($paths) {
                if (Remove-Tunnel -Paths $paths -Name $script:TunnelName) { Ok 'اتصال مهمان قطع شد.' }
                else { Warn 'اتصال مهمانی برقرار نبود.' }
            } else { Bad 'WireGuard نصب نیست.' }
            break
        }
        { $HostTunnel } { if (-not $paths) { $paths = Get-WireGuardPathsOrInstall }
                          if ($paths -and (Start-Hosting -EndpointOverride $Endpoint)) { $exitCode = 0 } else { $exitCode = 1 }
                          break }
        { $Status }     { Show-Status -Paths $paths; break }
        { $Connect }    { if (Connect-Tunnel -Target $Connect) { $exitCode = 0 } else { $exitCode = 2 }; break }
        default {
            Head 'چه کاری انجام شود؟'
            Say '  1) میزبانی: شبکهٔ این کامپیوتر را با دیگران شریک شو'
            Say '  2) مهمان: به شبکهٔ کس دیگری وصل شو'
            Say '  3) وضعیت'
            $choice = Read-Host '  >'
            switch ($choice) {
                '1' {
                    $name = Read-Host '  نام فردی که دعوت می‌کنی'
                    if ($name) { Add-Person -Name $name | Out-Null }
                    if (Start-Hosting -EndpointOverride $Endpoint) { $exitCode = 0 } else { $exitCode = 1 }
                }
                '2' {
                    $typed = Read-Host '  کد اشتراک یا آدرس میزبان'
                    if (-not $typed) { Bad 'چیزی وارد نشد.'; $exitCode = 1 }
                    elseif (Connect-Tunnel -Target $typed) { $exitCode = 0 }
                    else { $exitCode = 2 }
                }
                '3' { Show-Status -Paths $paths }
                default { Bad 'انتخاب شناخته نشد.'; $exitCode = 1 }
            }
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
