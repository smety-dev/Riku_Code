$ErrorActionPreference = 'Stop'
[void][Reflection.Assembly]::Load('System.IO.Compression, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089')
[void][Reflection.Assembly]::Load('System.IO.Compression.FileSystem, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089')

$root = [IO.Path]::GetFullPath($env:RIKU_RUNTIME_STAGE)
$zipPath = [IO.Path]::Combine($root, 'riku-runtime.zip')
$manifest = [IO.Path]::Combine($root, 'riku-runtime-manifest.tsv')
$zip = [IO.Compression.ZipFile]::OpenRead($zipPath)
$sha = [Security.Cryptography.SHA256]::Create()
try {
    if ($zip.Entries.Count -gt 512) { throw 'Too many archive entries' }
    $files = @($zip.Entries | Where-Object { -not $_.FullName.Replace('\','/').EndsWith('/') })
    $server = @($files | Where-Object { $_.FullName.Replace('\','/').Split('/')[-1] -ieq 'llama-server.exe' })
    if ($server.Count -ne 1) { throw 'Unexpected executable layout' }
    $serverPath = $server[0].FullName.Replace('\','/')
    $prefix = $serverPath.Substring(0, $serverPath.LastIndexOf('/') + 1)
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    [void]$seen.Add('riku-runtime.zip')
    [void]$seen.Add('riku-runtime-manifest.tsv')
    $entries = @(
        foreach ($entry in $files) {
            $name = $entry.FullName.Replace('\','/')
            if ($name.StartsWith($prefix, [StringComparison]::Ordinal)) {
                $name = $name.Substring($prefix.Length)
            } else {
                $name = 'riku-upstream-archive-files/' + $name
            }
            if (-not $seen.Add($name)) { throw 'Reserved or colliding runtime path' }
            # Only paths from the pinned archive are used. Reject traversal
            # independently of the installer before opening any local file.
            $target = $root
            foreach ($part in $name.Split('/')) {
                if ($part -notmatch '^[A-Za-z0-9_ .+-]+$' -or $part -in @('.', '..') -or
                    $part.EndsWith('.') -or $part.EndsWith(' ') -or
                    $part.Split('.')[0].TrimEnd() -match '^(CON|PRN|AUX|NUL|COM[0-9]|LPT[0-9])$') {
                    throw 'Unsafe manifest path'
                }
                $target = [IO.Path]::Combine($target, $part)
                if ([IO.File]::GetAttributes($target) -band [IO.FileAttributes]::ReparsePoint) { throw 'Linked runtime path' }
            }
            $actualFile = [IO.FileInfo]::new($target)
            if ($actualFile.Length -ne $entry.Length) { throw 'Runtime file size mismatch' }
            $expectedStream = $entry.Open()
            $actualStream = [IO.File]::OpenRead($target)
            try {
                $expected = [BitConverter]::ToString($sha.ComputeHash($expectedStream)).Replace('-','').ToLowerInvariant()
                $actual = [BitConverter]::ToString($sha.ComputeHash($actualStream)).Replace('-','').ToLowerInvariant()
                if ($actual -cne $expected) { throw 'Runtime file digest mismatch' }
                $name + [char]9 + $entry.Length.ToString([Globalization.CultureInfo]::InvariantCulture) + [char]9 + $expected
            } finally { $actualStream.Dispose(); $expectedStream.Dispose() }
        }
    )
    $pending = [Collections.Generic.Stack[string]]::new()
    $pending.Push($root)
    $fileCount = 0
    $visited = 0
    while ($pending.Count -gt 0) {
        foreach ($child in [IO.Directory]::EnumerateFileSystemEntries($pending.Pop())) {
            $visited++
            if ($visited -gt 4096) { throw 'Too many installed runtime entries' }
            $attributes = [IO.File]::GetAttributes($child)
            if ($attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Linked entry in runtime' }
            if ($attributes -band [IO.FileAttributes]::Directory) { $pending.Push($child); continue }
            $relative = $child.Substring($root.Length + 1).Replace('\','/')
            if (-not $seen.Contains($relative)) { throw 'Unexpected runtime file' }
            $fileCount++
        }
    }
    $header = 'riku-runtime-manifest-v1' + [char]9 + $env:RIKU_RUNTIME_SHA256
    $manifestText = (@($header) + $entries) -join [char]10
    if ($env:RIKU_RUNTIME_MANIFEST_MODE -eq 'create') {
        if ($fileCount -ne $seen.Count - 1) { throw 'Incomplete runtime tree' }
        $output = [IO.File]::Open($manifest, [IO.FileMode]::CreateNew)
        try {
            $bytes = [Text.Encoding]::UTF8.GetBytes($manifestText)
            $output.Write($bytes, 0, $bytes.Length)
        } finally { $output.Dispose() }
    } else {
        if ($fileCount -ne $seen.Count) { throw 'Incomplete runtime tree' }
        if ([IO.FileInfo]::new($manifest).Length -gt 256KB -or
            [IO.File]::ReadAllText($manifest) -cne $manifestText) { throw 'Runtime manifest mismatch' }
    }
} finally { $sha.Dispose(); $zip.Dispose() }
