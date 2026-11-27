# Private CPU preview only. Run from repository root after cargo build --release.
$ErrorActionPreference = 'Stop'
$tag = 'b10897'
$asset = "llama-$tag-bin-win-cpu-x64.zip"
$expected = '1755dc055007b691fb8ac2552e6908cb3bb8dedc75df2aa6bd4a44d6a68662b2'
$root = Join-Path (Get-Location) 'dist'
$package = Join-Path $root 'Riku-Code-v0.1.0-Windows-x64-CPU-preview'
if (Test-Path -LiteralPath $package) { throw 'Package directory already exists; use a clean build directory.' }
$work = Join-Path ([IO.Path]::GetTempPath()) ("riku-runtime-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work, $package | Out-Null
try {
    $archive = Join-Path $work $asset
    Invoke-WebRequest -Uri "https://github.com/ggml-org/llama.cpp/releases/download/$tag/$asset" -OutFile $archive
    $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash.ToLowerInvariant()
    if ($actual -ne $expected) { throw 'Upstream runtime checksum mismatch.' }
    $unpacked = Join-Path $work 'unpacked'
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($archive)
    try {
        foreach ($entry in $zip.Entries) {
            $name = $entry.FullName.Replace('\','/')
            if ($name.StartsWith('/') -or $name.Contains(':') -or ($name.Split('/') -contains '..')) {
                throw "Unexpected archive entry: $name"
            }
        }
    } finally { $zip.Dispose() }
    Expand-Archive -LiteralPath $archive -DestinationPath $unpacked
    $servers = @(Get-ChildItem -LiteralPath $unpacked -Recurse -File -Filter 'llama-server.exe')
    if ($servers.Count -ne 1) { throw 'Expected exactly one llama-server.exe.' }
    $engine = Join-Path $package 'engine'
    New-Item -ItemType Directory -Path $engine | Out-Null
    Copy-Item -Path (Join-Path $servers[0].Directory.FullName '*') -Destination $engine -Recurse
    # Preserve the entire upstream archive's notices and documentation separately.
    $notices = Join-Path $package 'upstream-notices'
    New-Item -ItemType Directory -Path $notices | Out-Null
    $noticeFiles = @(Get-ChildItem -LiteralPath $unpacked -Recurse -File | Where-Object { $_.Name -match '^(license|licence|notice|copying|readme|third.party)' })
    foreach ($file in $noticeFiles) {
        $relative = [IO.Path]::GetRelativePath($unpacked, $file.FullName)
        $dest = Join-Path $notices $relative
        New-Item -ItemType Directory -Path (Split-Path $dest -Parent) -Force | Out-Null
        Copy-Item -LiteralPath $file.FullName -Destination $dest
    }
    Copy-Item -LiteralPath 'target/release/riku-code.exe', 'README.md', 'THIRD_PARTY.md', 'licenses/llama.cpp-MIT.txt' -Destination $package
    Set-Content -LiteralPath (Join-Path $package 'runtime-version.txt') -Value "$tag $asset SHA256 $expected"
    & (Join-Path $engine 'llama-server.exe') --version
    if ($LASTEXITCODE -ne 0) { throw 'llama-server version smoke test failed.' }
    $output = "$package.zip"
    Compress-Archive -LiteralPath $package -DestinationPath $output -CompressionLevel Optimal
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $output).Hash.ToLowerInvariant()
    Set-Content -LiteralPath "$output.sha256" -Value "$hash  $([IO.Path]::GetFileName($output))" -Encoding ascii
    Write-Host "Built private preview: $output"
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force
}
