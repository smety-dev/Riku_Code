$ErrorActionPreference = 'Stop'
[void][Reflection.Assembly]::Load('System.IO.Compression, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089')
[void][Reflection.Assembly]::Load('System.IO.Compression.FileSystem, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089')
$root = Join-Path ([IO.Path]::GetTempPath()) ('riku-manifest-fixture-' + [Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($root)
$archive = Join-Path $root 'riku-runtime.zip'
$manifest = Join-Path $root 'riku-runtime-manifest.tsv'
$dll = Join-Path $root 'ggml-vulkan.dll'
$extra = Join-Path $root 'extra.dll'
function Assert-Rejected {
    $caught = $false
    try { & $verifyManifest } catch { $caught = $true }
    if (-not $caught) { throw 'Modified runtime was accepted' }
}
try {
    $entries = [ordered]@{ 'bin/llama-server.exe' = 11; 'bin/ggml-vulkan.dll' = 22; 'LICENSE' = 55 }
    $zip = [IO.Compression.ZipFile]::Open($archive, [IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($name in $entries.Keys) {
            $entry = $zip.CreateEntry($name)
            $stream = $entry.Open()
            try { $stream.WriteByte($entries[$name]) } finally { $stream.Dispose() }
        }
    } finally { $zip.Dispose() }
    [IO.File]::WriteAllBytes((Join-Path $root 'llama-server.exe'), [byte[]]@(11))
    [IO.File]::WriteAllBytes($dll, [byte[]]@(22))
    $outside = Join-Path $root 'riku-upstream-archive-files'
    [void][IO.Directory]::CreateDirectory($outside)
    [IO.File]::WriteAllBytes((Join-Path $outside 'LICENSE'), [byte[]]@(55))

    $env:RIKU_RUNTIME_STAGE = '\\?\' + $root
    $env:RIKU_RUNTIME_SHA256 = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    $env:RIKU_RUNTIME_MANIFEST_MODE = 'create'
    # Match the Rust verifier's read-only sharing guard on the pinned ZIP.
    $locked = [IO.File]::Open($archive, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
    try {
        & { $PSModuleAutoLoadingPreference = 'None'; & $verifyManifest }
        $baseline = [IO.File]::ReadAllText($manifest)
        $env:RIKU_RUNTIME_MANIFEST_MODE = 'verify'
        & $verifyManifest
        [IO.File]::WriteAllBytes($dll, [byte[]]@(23))
        $oldDigest = ($baseline.Split([char]10) | Where-Object { $_.StartsWith('ggml-vulkan.dll' + [char]9) }).Split([char]9)[2]
        $newDigest = (Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash.ToLowerInvariant()
        [IO.File]::WriteAllText($manifest, $baseline.Replace($oldDigest, $newDigest))
        Assert-Rejected
        [IO.File]::WriteAllBytes($dll, [byte[]]@(22))
        Assert-Rejected
        [IO.File]::WriteAllText($manifest, $baseline)
        [IO.File]::WriteAllBytes($extra, [byte[]]@(33))
        Assert-Rejected
        [IO.File]::Delete($extra)
        [IO.File]::Delete($dll)
        Assert-Rejected
        [IO.File]::WriteAllBytes($dll, [byte[]]@(22))
        & $verifyManifest
    } finally { $locked.Dispose() }
    'Runtime manifest fixture passed: valid tree, forged digest, edited manifest, extra DLL, missing DLL'
} finally { [IO.Directory]::Delete($root, $true) }
