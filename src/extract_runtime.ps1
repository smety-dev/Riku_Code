$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
# Load the .NET Framework assemblies without depending on PowerShell module autoloading.
[void][Reflection.Assembly]::Load('System.IO.Compression, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089')
[void][Reflection.Assembly]::Load('System.IO.Compression.FileSystem, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089')
$zip = [IO.Compression.ZipFile]::OpenRead($env:RIKU_RUNTIME_ARCHIVE)
try {
    if ($zip.Entries.Count -gt 512) { throw 'Too many archive entries' }
    $root = [IO.Path]::GetFullPath($env:RIKU_RUNTIME_STAGE)
    $prefix = $root.TrimEnd([char]92, [char]47) + [IO.Path]::DirectorySeparatorChar
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    $total = 0L
    $buffer = [byte[]]::new(65536)
    foreach ($entry in $zip.Entries) {
        $name = $entry.FullName.Replace('\', '/')
        $directory = $name.EndsWith('/')
        if ($directory) { $name = $name.Substring(0, $name.Length - 1) }
        $parts = $name.Split('/')
        if ($name.Length -gt 180 -or $parts.Count -gt 8 -or -not $seen.Add($name)) { throw 'Invalid or duplicate archive entry' }
        foreach ($part in $parts) {
            if ($part -notmatch '^[A-Za-z0-9_ .+-]+$' -or $part -in @('.', '..') -or
                $part.EndsWith('.') -or $part.EndsWith(' ') -or
                $part.Split('.')[0].TrimEnd() -match '^(CON|PRN|AUX|NUL|COM[0-9]|LPT[0-9])$') {
                throw 'Unsafe archive component'
            }
        }
        $type = ($entry.ExternalAttributes -shr 16) -band 0xF000
        if (($entry.ExternalAttributes -band 0x400) -or $type -notin @(0, 0x4000, 0x8000) -or
            ($type -eq 0x4000 -and -not $directory) -or ($type -eq 0x8000 -and $directory)) {
            throw 'Unsupported archive entry type'
        }
        $target = [IO.Path]::GetFullPath([IO.Path]::Combine($root, $name.Replace([char]47, [IO.Path]::DirectorySeparatorChar)))
        if (-not $target.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) { throw 'Archive entry escapes staging' }
        if ($directory) {
            if ($entry.Length -ne 0) { throw 'Directory contains data' }
            [void][IO.Directory]::CreateDirectory($target)
            continue
        }
        if ($entry.Length -gt 256MB -or $total + $entry.Length -gt 512MB) { throw 'Archive exceeds expanded size limit' }
        $total += $entry.Length
        [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($target))
        $inputStream = $entry.Open()
        try {
            $outputStream = [IO.File]::Open($target, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
            try {
                $written = 0L
                while (($count = $inputStream.Read($buffer, 0, $buffer.Length)) -ne 0) {
                    $written += $count
                    if ($written -gt $entry.Length) { throw 'Invalid expanded size' }
                    $outputStream.Write($buffer, 0, $count)
                }
                if ($written -ne $entry.Length) { throw 'Invalid expanded size' }
            } finally { $outputStream.Dispose() }
        } finally { $inputStream.Dispose() }
    }
} finally { $zip.Dispose() }
