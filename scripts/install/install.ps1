#Requires -Version 5.1
[CmdletBinding()]
param(
    [string] $Version,
    [switch] $VerifyOnly,
    [string] $FixtureDir
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$api = 'https://api.github.com/repos/SlumberMin/Minds'
$releases = 'https://github.com/SlumberMin/Minds/releases/download'
$target = 'x86_64-pc-windows-msvc'
$manifest = "manifest-$target.txt"
$stable = 'v(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)'
$headers = @{ 'User-Agent' = 'Minds-user-installer'; Accept = 'application/vnd.github+json' }

function Get-AssetHash([string] $Path) {
    return (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant()
}

function Get-ReleaseFile([string] $Name) {
    $path = Join-Path $work $Name
    if ($offline) {
        $source = Join-Path $FixtureDir $Name
        if (-not (Test-Path -LiteralPath $source -PathType Leaf)) { throw "Missing fixture: $Name" }
        [IO.File]::Copy((Get-Item -LiteralPath $source).FullName, $path)
    } else {
        $items = @($release.assets | Where-Object { $_.name -ieq $Name })
        if ($items.Count -ne 1 -or $items[0].name -cne $Name) {
            throw "Expected exactly one $Name on GitHub release $tag."
        }
        $asset = $items[0]
        $url = "$releases/$tag/$Name"
        if ($asset.browser_download_url -cne $url -or $asset.state -cne 'uploaded') {
            throw "Unexpected GitHub asset URL or state for $Name."
        }
        Write-Host "Downloading $url"
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $path -TimeoutSec 600
        if ((Get-Item -LiteralPath $path).Length -ne $asset.size) { throw "Wrong size: $Name" }
        if ($asset.PSObject.Properties['digest'] -and $asset.digest) {
            if ($asset.digest -cne ('sha256:' + (Get-AssetHash $path))) {
                throw "GitHub SHA-256 mismatch: $Name"
            }
        }
    }
    return $path
}

function Read-Manifest([string] $Path) {
    $lines = [IO.File]::ReadAllLines($Path)
    if ($lines.Count -lt 4 -or $lines[0] -cne "ref=$tag" -or
        $lines[1] -cnotmatch '\Asha=[0-9a-f]{40}\z' -or $lines[2] -cne "target=$target") {
        throw "Invalid manifest header for $tag / $target."
    }
    $commit = $lines[1].Substring(4)
    if (-not $offline) {
        $resolved = Invoke-RestMethod -UseBasicParsing -Uri "$api/commits/$tag" -Headers $headers -TimeoutSec 45
        if ($commit -cne $resolved.sha) { throw "Manifest commit does not match GitHub tag $tag." }
    }

    # GitHub v0.1.x used sha256sum binary mode and listed the manifest itself.
    $found = $null
    $seen = @{}
    $msi = '\AMinds_' + [regex]::Escape($number) + '_x64_[a-zA-Z-]+\.msi\z'
    foreach ($line in $lines[3..($lines.Count - 1)]) {
        if ($line -cnotmatch '\A([0-9a-fA-F]{64}) [ *]([A-Za-z0-9._-]+)\z') {
            throw 'Malformed manifest checksum.'
        }
        $file = $Matches[2]
        $hash = $Matches[1].ToLowerInvariant()
        if ($seen.ContainsKey($file)) { throw "Duplicate manifest entry: $file" }
        $seen[$file] = $true
        if ($file -ceq $installer) { $found = $hash }
        elseif ($file -cne $manifest -and $file -cnotmatch $msi) {
            throw "Unexpected manifest entry: $file"
        }
    }
    if (-not $found) { throw "Missing checksum for $installer." }
    Write-Host "Release $tag  commit $commit  target $target"
    return $found
}

function Assert-UserSession {
    $current = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($current)
    if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'Use a non-elevated PowerShell session for this per-user install.'
    }
}

function Test-UninstallEntry([string] $Location) {
    $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Minds'
    if (-not (Test-Path -LiteralPath $key)) { return $false }
    $entry = Get-ItemProperty -LiteralPath $key
    $exe = Join-Path $Location 'minds-desktop.exe'
    if ($entry.DisplayName -ne 'Minds' -or $entry.Publisher -ne 'minds' -or
        $entry.InstallLocation.Trim('"') -ne $Location -or
        -not (Test-Path -LiteralPath $exe -PathType Leaf) -or
        (Get-Item -LiteralPath $exe).Length -eq 0 -or
        (([IO.File]::GetAttributes($Location) -bor [IO.File]::GetAttributes($exe)) -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Unrecognized Minds installation. No automatic replacement is allowed.'
    }
    if ($entry.DisplayVersion -cne $number) {
        throw "Installed version $($entry.DisplayVersion) differs from $number. Manage upgrades or downgrades manually."
    }
    return $true
}

function Install-Minds([string] $Package) {
    $local = [Environment]::GetFolderPath('LocalApplicationData')
    $destination = Join-Path $local 'Minds'
    $uninstall = 'Software\Microsoft\Windows\CurrentVersion\Uninstall'
    foreach ($base in @("HKCU:\$uninstall", "HKLM:\$uninstall",
            'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall')) {
        if (-not (Test-Path -LiteralPath $base)) { continue }
        foreach ($key in Get-ChildItem -LiteralPath $base) {
            if ($key.GetValue('DisplayName') -eq 'Minds' -and
                ($base -ne "HKCU:\$uninstall" -or $key.PSChildName -ne 'Minds')) {
                throw "Another Minds installation exists ($($key.GetValue('DisplayVersion'))). Manage it manually."
            }
        }
    }
    if (Test-UninstallEntry $destination) {
        Write-Host "Minds $tag is already installed in $destination."
        return
    }
    if ([IO.Directory]::GetFileSystemEntries($local, 'Minds').Length -or
        (Test-Path -LiteralPath 'HKCU:\Software\minds\Minds')) {
        throw "Existing file, directory or installation record for $destination. Check it manually."
    }
    foreach ($folder in @('DesktopDirectory', 'Programs')) {
        $parent = [Environment]::GetFolderPath($folder)
        if ($parent -and [IO.Directory]::Exists($parent) -and
            [IO.Directory]::GetFileSystemEntries($parent, 'Minds.lnk').Length) {
            throw "Refusing to replace an existing shortcut in $parent."
        }
    }
    if (Get-Process -Name 'minds-desktop' -ErrorAction SilentlyContinue) {
        throw 'Minds is running. Close it before installing.'
    }

    # NSIS requires /D= to be the final, unquoted argument, even for paths with spaces.
    $process = Start-Process -FilePath $Package -ArgumentList "/S /D=$destination" -Wait -PassThru -WindowStyle Hidden
    if ($process.ExitCode -ne 0) { throw "NSIS installer exited with code $($process.ExitCode)." }
    if (-not (Test-UninstallEntry $destination)) {
        throw "NSIS exited without a verified installation. Inspect $destination manually."
    }
    Write-Host "Installed Minds $tag in $destination. Open Minds from the Start menu."
}

$work = $null
$failed = $false
try {
    $arch = $env:PROCESSOR_ARCHITECTURE
    if ($env:PROCESSOR_ARCHITEW6432) { $arch = $env:PROCESSOR_ARCHITEW6432 }
    if ($env:OS -ne 'Windows_NT' -or $arch -ne 'AMD64') { throw 'Windows x64 is required.' }
    $offline = $PSBoundParameters.ContainsKey('FixtureDir')
    $pinned = $PSBoundParameters.ContainsKey('Version')
    if ($offline -and (-not $VerifyOnly -or -not $pinned -or -not $FixtureDir)) {
        throw '-FixtureDir requires -VerifyOnly and -Version.'
    }
    if (-not $VerifyOnly) {
        if (-not [Environment]::Is64BitProcess) { throw 'Use 64-bit PowerShell.' }
        Assert-UserSession
    }
    $tag = $Version
    if ($pinned) {
        if ($tag -cmatch '\A[0-9]') { $tag = "v$tag" }
        if ($tag -cnotmatch "\A$stable\z") { throw 'Expected a stable version such as v0.2.0.' }
    }
    if ($offline) {
        Write-Host 'OFFLINE fixture check only. GitHub origin is not verified.'
    } else {
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        $selector = if ($pinned) { "tags/$tag" } else { 'latest' }
        $release = Invoke-RestMethod -UseBasicParsing -Uri "$api/releases/$selector" -Headers $headers -TimeoutSec 45
        if ($release.draft -ne $false -or $release.prerelease -ne $false -or
            $release.tag_name -cnotmatch "\A$stable\z" -or ($pinned -and $release.tag_name -cne $tag)) {
            throw 'Expected a matching public stable GitHub release.'
        }
        $tag = $release.tag_name
    }
    $number = $tag.Substring(1)
    $installer = "Minds_$($number)_x64-setup.exe"
    $privatePath = Join-Path ([IO.Path]::GetTempPath()) ('minds-' + [guid]::NewGuid().ToString('N'))
    $work = (New-Item -ItemType Directory -Path $privatePath).FullName
    $expected = Read-Manifest (Get-ReleaseFile $manifest)
    $package = Get-ReleaseFile $installer
    if ((Get-AssetHash $package) -cne $expected) { throw "Manifest SHA-256 mismatch: $installer" }
    $stream = [IO.File]::OpenRead($package)
    try {
        if ($stream.ReadByte() -ne 77 -or $stream.ReadByte() -ne 90) { throw 'Invalid Windows installer header.' }
    } finally { $stream.Dispose() }
    Write-Host "Verified $installer  SHA-256 $expected"
    if (-not $VerifyOnly) { Install-Minds $package }
} catch {
    [Console]::Error.WriteLine("Minds installation failed: $($_.Exception.Message)")
    $failed = $true
} finally {
    if ($work) {
        foreach ($name in @($manifest, $installer)) { [IO.File]::Delete((Join-Path $work $name)) }
        [IO.Directory]::Delete($work)
    }
}
if ($failed) { exit 1 }
exit 0
