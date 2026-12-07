$ErrorActionPreference = 'Stop'

# Check relative links and anchors of Markdown files in the working tree.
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
$paths = & git -C $root -c core.quotepath=false ls-files --cached --others --exclude-standard -- '*.md'
if ($LASTEXITCODE -ne 0) { throw 'Could not list the repository Markdown files.' }
$files = $paths | Sort-Object -Unique | ForEach-Object {
    $path = Join-Path $root $_
    if (Test-Path -LiteralPath $path -PathType Leaf) {
        Get-Item -LiteralPath $path
    }
}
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
