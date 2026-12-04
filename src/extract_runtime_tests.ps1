$ErrorActionPreference = 'Stop'
[void][Reflection.Assembly]::Load('System.IO.Compression, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089')
[void][Reflection.Assembly]::Load('System.IO.Compression.FileSystem, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089')
$checkRoot = Join-Path ([IO.Path]::GetTempPath()) ('riku-zip-fixture-' + [Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($checkRoot)
function Test-Archive([string[]] $names, [bool] $accepted, [int] $attributes = 0, [bool] $verbatim = $false) {
    $case = Join-Path $checkRoot ([Guid]::NewGuid().ToString('N'))
    $stage = Join-Path $case 'output'
    [void][IO.Directory]::CreateDirectory($stage)
    $archive = Join-Path $case 'fixture.zip'
    $stream = [IO.File]::Open($archive, [IO.FileMode]::CreateNew)
    try {
        $zip = [IO.Compression.ZipArchive]::new($stream, [IO.Compression.ZipArchiveMode]::Create, $true)
        try {
            foreach ($name in $names) {
                $entry = $zip.CreateEntry($name)
                $entry.ExternalAttributes = $attributes
                $entryStream = $entry.Open()
                try { $entryStream.WriteByte(42) } finally { $entryStream.Dispose() }
            }
        } finally { $zip.Dispose() }
    } finally { $stream.Dispose() }
    $prefix = if ($verbatim) { '\\?\' } else { '' }
    $env:RIKU_RUNTIME_ARCHIVE = $prefix + $archive
    $env:RIKU_RUNTIME_STAGE = $prefix + $stage
    $result = $true
    try {
        & {
            $PSModuleAutoLoadingPreference = 'None'
            & $extractor
        }
    } catch {
        if ($accepted) { throw }
        $result = $false
    }
    if ($result -ne $accepted) { throw ('Unexpected extraction result: ' + ($names -join ', ')) }
    if ([IO.File]::Exists((Join-Path $case 'escape.exe'))) { throw 'Wrote outside staging' }
    if ($accepted -and [IO.File]::ReadAllBytes((Join-Path $stage 'bin\llama-server.exe'))[0] -ne 42) { throw 'Incorrect fixture bytes' }
}
try {
    Test-Archive @('bin/llama-server.exe', 'LICENSE') $true
    Test-Archive @('bin/llama-server.exe', 'LICENSE') $true 0 $true
    Test-Archive @('../escape.exe') $false
    Test-Archive @('C:/fixture/escape.exe') $false
    Test-Archive @('bin/CON .txt') $false
    Test-Archive @('bin/entry.dll:stream') $false
    Test-Archive @('bin/A.dll','bin/a.dll') $false
    Test-Archive @('symlink') $false (-1610612736)
    Test-Archive @(1..513 | ForEach-Object { ($_.ToString() + '.dll') }) $false
    '9 runtime ZIP fixture cases passed'
} finally {
    [IO.Directory]::Delete($checkRoot, $true)
}
