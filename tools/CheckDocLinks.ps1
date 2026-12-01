$ErrorActionPreference = 'Stop'

# Check relative links and anchors of tracked Markdown files.
# Run from the repository root: powershell -NoProfile -File tools/CheckDocLinks.ps1

function Get-Slugs([string]$path) {
    $inFence = $false
    $slugs = @{}
    foreach ($line in [IO.File]::ReadAllLines($path)) {
        if ($line -match '^\s*(```|~~~)') { $inFence = -not $inFence; continue }
        if (-not $inFence -and $line -match '^#{1,6}\s+(.+?)\s*#*\s*$') {
            $slug = ($Matches[1].ToLowerInvariant() -replace '[^\p{L}\p{N}\p{M} _-]', '') -replace ' ', '-'
            $slugs[$slug] = $true
        }
    }
    $slugs
}

$root = (& git rev-parse --show-toplevel).Trim()
if (-not $root) { throw 'Not inside a git repository.' }

function Get-RelativePath([string]$full) {
    $full.Substring($root.Length).TrimStart('\', '/') -replace '\\', '/'
}

$broken = @()
$files = & git ls-files -- '*.md' |
    Where-Object { Test-Path -LiteralPath (Join-Path $root $_) } |
    ForEach-Object { Get-Item -LiteralPath (Join-Path $root $_) }
foreach ($file in $files) {
    $text = [IO.File]::ReadAllText($file.FullName)
    # Code spans and fenced blocks hold examples, not links.
    $text = [regex]::Replace($text, '(?ms)^[ \t]*(```|~~~).*?^[ \t]*\1[ \t]*$', '')
    $text = [regex]::Replace($text, '`[^`\r\n]*`', '')
    foreach ($m in [regex]::Matches($text, '\]\(([^)\s]+)\)')) {
        $link = $m.Groups[1].Value
        if ($link -match '^(https?:|mailto:)') { continue }
        $parts = $link -split '#', 2
        $target = if ($parts[0]) { Join-Path $file.DirectoryName $parts[0] } else { $file.FullName }
        $exists = try { Test-Path -LiteralPath $target } catch { $false }
        if (-not $exists) {
            $broken += "$(Get-RelativePath $file.FullName): $link (missing file)"
            continue
        }
        if ($parts.Count -eq 2 -and $target -like '*.md') {
            $anchor = [Uri]::UnescapeDataString($parts[1])
            if (-not (Get-Slugs (Resolve-Path -LiteralPath $target).Path).ContainsKey($anchor)) {
                $broken += "$(Get-RelativePath $file.FullName): $link (missing anchor)"
            }
        }
    }
}

if ($broken.Count) { $broken; exit 1 } else { 'all links resolve' }
