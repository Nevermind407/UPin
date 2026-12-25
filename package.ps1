param(
    [string]$TargetDir = (Join-Path $PSScriptRoot 'target')
)

$ErrorActionPreference = 'Stop'
$projectDir = $PSScriptRoot
$distDir = Join-Path $projectDir 'dist'
$releaseDir = Join-Path $TargetDir 'release'
$packageDir = Join-Path $TargetDir 'package'

$cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
if (-not (Test-Path -LiteralPath $cargo)) {
    $cargo = 'cargo'
}

# Release archives do not need the Visual C++ Redistributable.
$remapHome = $env:USERPROFILE
$remapCargo = Join-Path $remapHome '.cargo'
$env:RUSTFLAGS = @(
    '-C target-feature=+crt-static'
    '-C strip=symbols'
    '-C link-arg=/DEBUG:NONE'
    "--remap-path-prefix=$remapHome=C:\redacted"
    "--remap-path-prefix=$remapCargo=C:\cargo"
) -join ' '

function Invoke-CargoBuild([string[]]$ExtraArguments) {
    & $cargo build --release --locked --workspace --target-dir $TargetDir @ExtraArguments
    if ($LASTEXITCODE -ne 0) {
        throw "Build failed (exit code $LASTEXITCODE)."
    }
}

function Copy-UpinFiles([string]$Destination, [switch]$Portable) {
    if (Test-Path -LiteralPath $Destination) {
        Remove-Item -LiteralPath $Destination -Recurse -Force
    }
    New-Item -ItemType Directory -Path $Destination -Force | Out-Null

    $files = @(
        (Join-Path $releaseDir 'upin.exe'),
        (Join-Path $releaseDir 'upin_hook.dll'),
        (Join-Path $projectDir 'README.md'),
        (Join-Path $projectDir 'LICENSE')
    )
    if (-not $Portable) {
        $files += (Join-Path $projectDir 'uninstall.cmd')
    }
    foreach ($file in $files) {
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) {
            throw "Archive input not found: $file"
        }
        Copy-Item -LiteralPath $file -Destination $Destination -Force
    }
}

function New-UpinArchive([string]$Name, [string]$SourceDirectory) {
    $archivePath = Join-Path $distDir $Name
    if (Test-Path -LiteralPath $archivePath) {
        Remove-Item -LiteralPath $archivePath -Force
    }
    $stream = [System.IO.File]::Open($archivePath, [System.IO.FileMode]::Create)
    try {
        $archive = [System.IO.Compression.ZipArchive]::new($stream, [System.IO.Compression.ZipArchiveMode]::Create)
        try {
            $prefix = $SourceDirectory.TrimEnd('\', '/') + [System.IO.Path]::DirectorySeparatorChar
            foreach ($file in Get-ChildItem -LiteralPath $SourceDirectory -Recurse -File -Force | Sort-Object FullName) {
                $entryName = $file.FullName.Substring($prefix.Length).Replace('\', '/')
                [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                    $archive,
                    $file.FullName,
                    $entryName,
                    [System.IO.Compression.CompressionLevel]::Optimal
                )
            }
        } finally {
            $archive.Dispose()
        }
    } finally {
        $stream.Dispose()
    }

    $archive = [System.IO.Compression.ZipFile]::OpenRead($archivePath)
    try {
        $names = @($archive.Entries | ForEach-Object { $_.FullName })
    } finally {
        $archive.Dispose()
    }
    $hash = (Get-FileHash -LiteralPath $archivePath -Algorithm SHA256).Hash
    Write-Host ("{0}: {1} bytes, SHA-256 {2}" -f $Name, (Get-Item -LiteralPath $archivePath).Length, $hash)
    Write-Host ("  {0}" -f ($names -join ', '))
}

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
New-Item -ItemType Directory -Path $distDir -Force | Out-Null

Push-Location $projectDir
try {
    Invoke-CargoBuild
    $standardDir = Join-Path $packageDir 'UPin-win64'
    Copy-UpinFiles $standardDir
    New-UpinArchive 'UPin-win64.zip' $standardDir

    Invoke-CargoBuild @('--features', 'upin/portable')
    $portableDir = Join-Path $packageDir 'UPin-portable-win64'
    Copy-UpinFiles $portableDir -Portable
    New-UpinArchive 'UPin-portable-win64.zip' $portableDir
} finally {
    Pop-Location
}
