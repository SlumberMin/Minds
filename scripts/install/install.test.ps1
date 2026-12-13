#Requires -Version 5.1
# Offline only. No installer in this test is a runnable program.
$ErrorActionPreference = 'Stop'
$entry = Join-Path $PSScriptRoot 'install.ps1'
$ps = (Get-Process -Id $PID).Path
$root = [IO.Path]::Combine([IO.Path]::GetTempPath(), 'minds fixture ' + [guid]::NewGuid().ToString('N'))
$fixture = (New-Item -ItemType Directory -Path $root).FullName
$target = 'x86_64-pc-windows-msvc'
$name = 'Minds_1.2.3_x64-setup.exe'
$file = Join-Path $fixture $name
$manifest = Join-Path $fixture "manifest-$target.txt"
$head = @('ref=v1.2.3', ('sha=' + 'a' * 40), "target=$target")
$checks = 0

function Test-Fixture([string] $Label, [string[]] $Lines, [string] $Expected,
    [string] $Version = '1.2.3', [switch] $NoVerify) {
    [IO.File]::WriteAllLines($manifest, $Lines)
    $options = @('-NoProfile', '-NonInteractive', '-File', $entry, '-FixtureDir', $fixture, '-Version', $Version)
    if (-not $NoVerify) { $options += '-VerifyOnly' }
    # Capture native stderr on both Windows PowerShell 5.1 and PowerShell 7.
    $ErrorActionPreference = 'Continue'
    $log = (& $ps @options 2>&1 | Out-String)
    $code = $LASTEXITCODE
    if (($code -eq 0) -ne ($Expected -eq 'Verified') -or $log -notmatch $Expected) {
        throw "Unexpected result for $Label ($code): $log"
    }
    $script:checks++
}

try {
    [IO.File]::WriteAllText($file, 'MZ-test')
    $digest = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
    $row = "$digest  $name"
    $valid = $head + @("$digest  Minds_1.2.3_x64_en-US.msi", $row)
    Test-Fixture 'current' $valid 'Verified'
    Test-Fixture 'legacy' ($head + @("$digest *$name", "$digest *manifest-$target.txt")) 'Verified' 'v1.2.3'
    Test-Fixture 'duplicate' ($valid + $row) 'Duplicate'
    Test-Fixture 'missing' ($head + "$digest  Minds_1.2.3_x64_en-US.msi") 'Missing checksum'
    Test-Fixture 'wrong tag' (@('ref=v2.0.0') + $valid[1..4]) 'Invalid manifest'
    Test-Fixture 'wrong target' ($valid[0..1] + @('target=other', $row)) 'Invalid manifest'
    Test-Fixture 'bad commit' (@($head[0], 'sha=oops', $head[2], $row)) 'Invalid manifest'
    Test-Fixture 'bad name' ($valid + "$digest  ../$name") 'Malformed'
    Test-Fixture 'prerelease' $valid 'stable version' 'v1.2.3-beta'
    Test-Fixture 'no install from fixtures' $valid 'requires -VerifyOnly' -NoVerify
    [IO.File]::WriteAllText($file, 'MZ-changed')
    Test-Fixture 'tampered' $valid 'SHA-256 mismatch'
    [IO.File]::WriteAllText($file, 'HTML error')
    $digest = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
    Test-Fixture 'invalid container' ($head + "$digest  $name") 'Invalid Windows'
    Write-Host "$checks Windows fixture checks passed."
} finally {
    [IO.File]::Delete($manifest)
    [IO.File]::Delete($file)
    [IO.Directory]::Delete($fixture)
}
