<#
.SYNOPSIS
    Generate an architecture & API overview snapshot of the ScriptSaber repository
    without exposing implementation bodies.
.DESCRIPTION
    Run from the repository root:
        powershell -NoProfile -File tools/RepoOverview.ps1
        powershell -NoProfile -File tools/RepoOverview.ps1 -OutDir C:\path\to\audit-workspace
#>
param(
    [string]$OutDir = '',
    [switch]$NoDocs
)

$ErrorActionPreference = 'Stop'
$utf8NoBom = [Text.UTF8Encoding]::new($false)

$root = (& git rev-parse --show-toplevel).Trim()
if (-not $root) { throw 'Not inside a git repository.' }
$root = [IO.Path]::GetFullPath($root)

if (-not $OutDir) {
    $OutDir = Join-Path $root 'target\repo-overview'
} elseif (-not [IO.Path]::IsPathRooted($OutDir)) {
    $OutDir = [IO.Path]::GetFullPath((Join-Path (Get-Location).Path $OutDir))
}

[void][IO.Directory]::CreateDirectory($OutDir)

function Write-Utf8([string]$path, [string]$content) {
    $dir = [IO.Path]::GetDirectoryName($path)
    if ($dir -and -not [IO.Directory]::Exists($dir)) {
        [void][IO.Directory]::CreateDirectory($dir)
    }
    [IO.File]::WriteAllText($path, $content, $utf8NoBom)
}

function Read-LinesUtf8([string]$path) {
    return ,([IO.File]::ReadAllLines($path, $utf8NoBom))
}

function Get-RepoFiles {
    $raw = & git -C $root ls-files --cached --others --exclude-standard
    $list = [Collections.Generic.List[string]]::new()
    foreach ($rel in $raw) {
        if (-not $rel) { continue }
        $norm = $rel -replace '\\', '/'
        if ($norm -match '(^|/)(target|node_modules|bin|obj|\.local-notes)/') { continue }
        $full = Join-Path $root ($norm -replace '/', '\')
        if ([IO.File]::Exists($full)) {
            $list.Add($norm)
        }
    }
    $list.Sort([StringComparer]::Ordinal)
    return $list
}

function Get-LineCount([string]$fullPath) {
    $ext = [IO.Path]::GetExtension($fullPath).ToLowerInvariant()
    $binaryExts = @('.png', '.jpg', '.jpeg', '.gif', '.ico', '.webp', '.dll', '.exe', '.pdb', '.wasm', '.unity3d', '.bundle', '.zip', '.7z', '.ttf', '.otf', '.woff', '.woff2', '.pdf', '.ogg')
    if ($binaryExts -contains $ext) { return -1 }
    try {
        return (Read-LinesUtf8 $fullPath).Length
    } catch {
        return -1
    }
}

function Get-Area([string]$rel) {
    if ($rel -like 'crates/abi/*') { return 'crates/abi (Rust)' }
    if ($rel -like 'crates/model/*') { return 'crates/model (Rust)' }
    if ($rel -like 'crates/geometry/*') { return 'crates/geometry (Rust)' }
    if ($rel -like 'crates/frame/*') { return 'crates/frame (Rust)' }
    if ($rel -like 'crates/lang/*') { return 'crates/lang (Rust)' }
    if ($rel -like 'crates/analysis/*') { return 'crates/analysis (Rust)' }
    if ($rel -like 'crates/ui/*') { return 'crates/ui (Rust)' }
    if ($rel -like 'mod/*') { return 'mod (C#)' }
    if ($rel -like 'crates/authoring/*') { return 'crates/authoring (Rust)' }
    if ($rel -like 'crates/preview/*') { return 'crates/preview (Rust)' }
    if ($rel -like 'crates/views/*') { return 'crates/views (Rust)' }
    if ($rel -like 'crates/studio/*') { return 'crates/studio (Rust)' }
    if ($rel -like 'crates/app/*') { return 'crates/app (Rust)' }
    if ($rel -like 'crates/ffi/*') { return 'crates/ffi (Rust/C)' }
    if ($rel -like 'hosts/desktop/*') { return 'desktop host (C++)' }
    if ($rel -like 'hosts/web/*') { return 'web host (JS)' }
    if ($rel -like 'tools/TestHarness/*') { return 'test-harness (PS)' }
    if ($rel -like 'tools/*') { return 'tools' }
    if ($rel -like 'docs/*' -or $rel -match '\.md$') { return 'docs' }
    if ($rel -like 'examples/*') { return 'examples' }
    return 'root/other'
}

# Gather files and line counts
$files = Get-RepoFiles
$fileInfos = [Collections.Generic.List[object]]::new()
foreach ($rel in $files) {
    $full = Join-Path $root ($rel -replace '/', '\')
    $lines = Get-LineCount $full
    $fileInfos.Add([PSCustomObject]@{
        Rel   = $rel
        Full  = $full
        Lines = $lines
        Ext   = [IO.Path]::GetExtension($rel).ToLowerInvariant()
        Area  = Get-Area $rel
    })
}

# ---------------------------------------------------------------------------
# 01-tree.txt: Directory tree with line counts
# ---------------------------------------------------------------------------
function Build-TreeText($infos) {
    $rootNode = @{ Dirs = [ordered]@{}; Files = [Collections.Generic.List[object]]::new() }
    foreach ($info in $infos) {
        $parts = $info.Rel -split '/'
        $cur = $rootNode
        for ($i = 0; $i -lt $parts.Length - 1; $i++) {
            $seg = $parts[$i]
            if (-not $cur.Dirs.Contains($seg)) {
                $cur.Dirs[$seg] = @{ Dirs = [ordered]@{}; Files = [Collections.Generic.List[object]]::new() }
            }
            $cur = $cur.Dirs[$seg]
        }
        $cur.Files.Add([PSCustomObject]@{
            Name  = $parts[$parts.Length - 1]
            Lines = $info.Lines
        })
    }

    $sb = [Text.StringBuilder]::new()
    [void]$sb.AppendLine('# Repository Tree (tracked + untracked, excluding build outputs)')
    [void]$sb.AppendLine('')

    function Render-Node($node, [string]$prefix) {
        $dirKeys = @($node.Dirs.Keys)
        $fileItems = @($node.Files)
        $total = $dirKeys.Count + $fileItems.Count
        $idx = 0

        foreach ($dk in $dirKeys) {
            $idx++
            $isLast = ($idx -eq $total)
            $branch = if ($isLast) { '`-- ' } else { '|-- ' }
            $nextPrefix = if ($isLast) { $prefix + '    ' } else { $prefix + '|   ' }
            [void]$sb.AppendLine("$prefix$branch$dk/")
            Render-Node $node.Dirs[$dk] $nextPrefix
        }
        foreach ($fi in $fileItems) {
            $idx++
            $isLast = ($idx -eq $total)
            $branch = if ($isLast) { '`-- ' } else { '|-- ' }
            $meta = if ($fi.Lines -ge 0) { " ($($fi.Lines) lines)" } else { ' (binary)' }
            [void]$sb.AppendLine("$prefix$branch$($fi.Name)$meta")
        }
    }

    Render-Node $rootNode ''
    return $sb.ToString()
}

# ---------------------------------------------------------------------------
# 02-dependencies.md: Cargo.toml, .csproj, package.json
# ---------------------------------------------------------------------------
function Build-DependenciesMd($infos) {
    $sb = [Text.StringBuilder]::new()
    [void]$sb.AppendLine('# Module & Project Dependencies')
    [void]$sb.AppendLine('')

    # Rust Cargo.toml
    [void]$sb.AppendLine('## Rust (`Cargo.toml`)')
    [void]$sb.AppendLine('')
    foreach ($info in ($infos | Where-Object { $_.Rel -match '(^|/)Cargo\.toml$' })) {
        [void]$sb.AppendLine("### ``$($info.Rel)``")
        $lines = Read-LinesUtf8 $info.Full
        $section = ''
        $keepSections = @('package', 'lib', 'workspace', 'dependencies', 'dev-dependencies', 'build-dependencies')
        $buf = [Collections.Generic.List[string]]::new()
        foreach ($line in $lines) {
            $trim = $line.Trim()
            if (-not $trim -or $trim.StartsWith('#')) { continue }
            if ($trim -match '^\[(.+)\]$') {
                $section = $Matches[1]
                $keep = ($keepSections -contains $section) -or ($section -like 'target.*.dependencies') -or ($section -like 'target.*.dev-dependencies')
                if ($keep) { $buf.Add($trim) }
                continue
            }
            $keep = ($keepSections -contains $section) -or ($section -like 'target.*.dependencies') -or ($section -like 'target.*.dev-dependencies')
            if ($keep) { $buf.Add("  $trim") }
        }
        if ($buf.Count -gt 0) {
            [void]$sb.AppendLine('```toml')
            foreach ($b in $buf) { [void]$sb.AppendLine($b) }
            [void]$sb.AppendLine('```')
        }
        [void]$sb.AppendLine('')
    }

    # C# .csproj
    [void]$sb.AppendLine('## C# (`.csproj`)')
    [void]$sb.AppendLine('')
    foreach ($info in ($infos | Where-Object { $_.Ext -eq '.csproj' })) {
        [void]$sb.AppendLine("### ``$($info.Rel)``")
        try {
            [xml]$xml = [IO.File]::ReadAllText($info.Full, $utf8NoBom)
            $tfms = @($xml.Project.PropertyGroup.TargetFramework | Where-Object { $_ })
            $outTypes = @($xml.Project.PropertyGroup.OutputType | Where-Object { $_ })
            if ($tfms.Count) { [void]$sb.AppendLine("- TargetFramework: ``$($tfms -join ', ')``") }
            if ($outTypes.Count) { [void]$sb.AppendLine("- OutputType: ``$($outTypes -join ', ')``") }

            $projRefs = @($xml.SelectNodes('//ProjectReference') | ForEach-Object { $_.GetAttribute('Include') } | Where-Object { $_ })
            if ($projRefs.Count) {
                [void]$sb.AppendLine('- ProjectReference:')
                foreach ($r in $projRefs) { [void]$sb.AppendLine("  - ``$r``") }
            }

            $pkgRefs = @($xml.SelectNodes('//PackageReference') | ForEach-Object {
                $inc = $_.GetAttribute('Include')
                $ver = $_.GetAttribute('Version')
                if ($ver) { "$inc ($ver)" } else { $inc }
            } | Where-Object { $_ })
            if ($pkgRefs.Count) {
                [void]$sb.AppendLine('- PackageReference:')
                foreach ($r in $pkgRefs) { [void]$sb.AppendLine("  - ``$r``") }
            }

            $asmRefs = @($xml.SelectNodes('//Reference') | ForEach-Object { $_.GetAttribute('Include') } | Where-Object { $_ })
            if ($asmRefs.Count) {
                $joined = ($asmRefs | ForEach-Object { '`' + $_ + '`' }) -join ', '
                [void]$sb.AppendLine("- Assembly References ($($asmRefs.Count)): $joined")
            }

            $ivt = @($xml.SelectNodes('//InternalsVisibleTo') | ForEach-Object { $_.GetAttribute('Include') } | Where-Object { $_ })
            if ($ivt.Count) {
                $joined = ($ivt | ForEach-Object { '`' + $_ + '`' }) -join ', '
                [void]$sb.AppendLine("- InternalsVisibleTo: $joined")
            }
        } catch {
            [void]$sb.AppendLine("- (Failed to parse XML: $($_.Exception.Message))")
        }
        [void]$sb.AppendLine('')
    }

    # Web package.json
    [void]$sb.AppendLine('## Web (`package.json`)')
    [void]$sb.AppendLine('')
    foreach ($info in ($infos | Where-Object { $_.Rel -match '(^|/)package\.json$' })) {
        [void]$sb.AppendLine("### ``$($info.Rel)``")
        try {
            $pkg = [IO.File]::ReadAllText($info.Full, $utf8NoBom) | ConvertFrom-Json
            if ($pkg.name) { [void]$sb.AppendLine("- Name: ``$($pkg.name)``") }
            if ($pkg.scripts) {
                [void]$sb.AppendLine('- Scripts:')
                foreach ($p in $pkg.scripts.PSObject.Properties) {
                    [void]$sb.AppendLine("  - ``$($p.Name)``: ``$($p.Value)``")
                }
            }
            if ($pkg.dependencies) {
                $deps = @($pkg.dependencies.PSObject.Properties | ForEach-Object { '`' + "$($_.Name)@$($_.Value)" + '`' })
                [void]$sb.AppendLine("- Dependencies: $($deps -join ', ')")
            }
            if ($pkg.devDependencies) {
                $devDeps = @($pkg.devDependencies.PSObject.Properties | ForEach-Object { '`' + "$($_.Name)@$($_.Value)" + '`' })
                [void]$sb.AppendLine("- DevDependencies: $($devDeps -join ', ')")
            }
        } catch {
            [void]$sb.AppendLine("- (Failed to parse JSON: $($_.Exception.Message))")
        }
        [void]$sb.AppendLine('')
    }

    return $sb.ToString()
}

# ---------------------------------------------------------------------------
# Signature Extraction Helpers (body-stripped)
# ---------------------------------------------------------------------------
function Collect-Signature([string[]]$lines, [int]$startIdx, [int]$maxLines = 16, [switch]$StopOnFatArrow, [switch]$KeepBraces) {
    $sb = [Text.StringBuilder]::new()
    $paren = 0
    $bracket = 0
    $angle = 0
    $done = $false

    for ($j = $startIdx; $j -lt [Math]::Min($lines.Length, $startIdx + $maxLines) -and -not $done; $j++) {
        $l = $lines[$j]
        # Strip line comment outside strings (simple heuristic)
        $l = ($l -replace '//.*$', '').Trim()
        if (-not $l) { continue }
        if ($sb.Length -gt 0) { [void]$sb.Append(' ') }

        $inStr = $false
        $strCh = [char]0
        for ($c = 0; $c -lt $l.Length; $c++) {
            $ch = $l[$c]
            if ($inStr) {
                if ($ch -eq '\' -and ($c + 1) -lt $l.Length) {
                    [void]$sb.Append($ch)
                    $c++
                    [void]$sb.Append($l[$c])
                    continue
                }
                if ($ch -eq $strCh) { $inStr = $false }
                [void]$sb.Append($ch)
                continue
            }
            if ($ch -eq '"' -or $ch -eq "'" -or $ch -eq '`') {
                # In Rust lifetimes like &'a str, single quote is not a string literal
                if ($ch -eq "'" -and ($c + 1) -lt $l.Length -and $l[$c + 1] -match '[A-Za-z_]') {
                    [void]$sb.Append($ch)
                    continue
                }
                $inStr = $true
                $strCh = $ch
                [void]$sb.Append($ch)
                continue
            }

            if ($ch -eq '(') { $paren++ }
            elseif ($ch -eq ')' -and $paren -gt 0) { $paren-- }
            elseif ($ch -eq '[') { $bracket++ }
            elseif ($ch -eq ']' -and $bracket -gt 0) { $bracket-- }
            elseif ($ch -eq '<') { $angle++ }
            elseif ($ch -eq '>' -and $angle -gt 0) {
                # Do not decrement on '->' or '=>'
                if ($c -gt 0 -and ($l[$c - 1] -eq '-' -or $l[$c - 1] -eq '=')) {
                    # return arrow or fat arrow
                } else {
                    $angle--
                }
            }

            if ($paren -eq 0 -and $bracket -eq 0 -and $angle -eq 0) {
                if ($ch -eq ';') {
                    $done = $true
                    break
                }
                if ($ch -eq '{' -and -not $KeepBraces) {
                    $done = $true
                    break
                }
                if ($StopOnFatArrow -and $ch -eq '=' -and ($c + 1) -lt $l.Length -and $l[$c + 1] -eq '>') {
                    $done = $true
                    break
                }
            }
            [void]$sb.Append($ch)
        }
    }
    return (($sb.ToString()) -replace '\s+', ' ').Trim()
}

function Extract-RustApi([string]$fullPath) {
    $lines = Read-LinesUtf8 $fullPath
    $out = [Collections.Generic.List[string]]::new()
    $braceDepth = 0
    $currentImpl = ''
    $implDepth = -1
    $inTestMod = $false
    $testModDepth = -1
    $pendingAttrs = [Collections.Generic.List[string]]::new()

    for ($i = 0; $i -lt $lines.Length; $i++) {
        $raw = $lines[$i]
        $trim = $raw.Trim()

        # Track cfg(test) module to exclude unit test blocks
        if (-not $inTestMod -and $trim -match '^#\[cfg\(test\)\]') {
            # Peek ahead for mod
            for ($k = $i + 1; $k -lt [Math]::Min($lines.Length, $i + 4); $k++) {
                if ($lines[$k].Trim() -match '^(pub\s+)?mod\s+') {
                    $inTestMod = $true
                    $testModDepth = $braceDepth
                    break
                }
            }
        }

        if (-not $inTestMod) {
            if ($trim -match '^#\[(repr\(C\)|unsafe\(no_mangle\)|no_mangle|wasm_bindgen.*)\]') {
                $pendingAttrs.Add($trim)
            } elseif ($trim -and -not $trim.StartsWith('#[') -and -not $trim.StartsWith('//')) {
                $attrPrefix = if ($pendingAttrs.Count -gt 0) { ($pendingAttrs -join ' ') + ' ' } else { '' }

                if ($braceDepth -eq 0) {
                    if ($trim -match '^(pub(\([^)]+\))?\s+)?mod\s+[A-Za-z0-9_]+') {
                        $sig = Collect-Signature $lines $i 4
                        $out.Add("L$($i+1): $attrPrefix$sig")
                    } elseif ($trim -match '^pub(\([^)]+\))?\s+use\s+') {
                        $sig = Collect-Signature $lines $i 8 -KeepBraces
                        $out.Add("L$($i+1): $sig")
                    } elseif ($trim -match '^pub(\([^)]+\))?\s+(struct|enum|trait|type|const|static)\s+') {
                        $sig = Collect-Signature $lines $i 10
                        $out.Add("L$($i+1): $attrPrefix$sig")
                    } elseif ($trim -match '^pub(\([^)]+\))?\s+(async\s+)?(unsafe\s+)?(extern\s+"[^"]+"\s+)?fn\s+') {
                        $sig = Collect-Signature $lines $i 16
                        $out.Add("L$($i+1): $attrPrefix$sig")
                    } elseif ($trim -match '^impl\b') {
                        $sig = Collect-Signature $lines $i 6
                        $currentImpl = $sig
                        $implDepth = $braceDepth
                    }
                } elseif ($currentImpl -and $braceDepth -eq ($implDepth + 1)) {
                    if ($trim -match '^pub(\([^)]+\))?\s+(async\s+)?(unsafe\s+)?(const\s+)?fn\s+' -or $trim -match '^pub(\([^)]+\))?\s+const\s+') {
                        $sig = Collect-Signature $lines $i 16
                        $out.Add("L$($i+1):   [$currentImpl] $attrPrefix$sig")
                    }
                }
                $pendingAttrs.Clear()
            } elseif (-not $trim.StartsWith('#[') -and -not $trim.StartsWith('//') -and -not $trim) {
                $pendingAttrs.Clear()
            }
        }

        # Update brace depth (rough but sufficient after stripping line comments and strings)
        $code = $raw -replace '//.*$', ''
        $code = $code -replace '"([^"\\]|\\.)*"', '""'
        $opens = ([regex]::Matches($code, '\{')).Count
        $closes = ([regex]::Matches($code, '\}')).Count
        $braceDepth += ($opens - $closes)
        if ($braceDepth -lt 0) { $braceDepth = 0 }
        if ($currentImpl -and $braceDepth -le $implDepth) {
            $currentImpl = ''
            $implDepth = -1
        }
        if ($inTestMod -and $braceDepth -le $testModDepth -and $closes -gt 0) {
            $inTestMod = $false
            $testModDepth = -1
        }
    }
    return $out
}

function Extract-CSharpApi([string]$fullPath) {
    $lines = Read-LinesUtf8 $fullPath
    $out = [Collections.Generic.List[string]]::new()
    $pendingAttr = ''

    for ($i = 0; $i -lt $lines.Length; $i++) {
        $trim = $lines[$i].Trim()
        if ($trim.StartsWith('//')) { continue }

        if ($trim -match '^\[(DllImport|StructLayout|InternalsVisibleTo)\b') {
            $pendingAttr = $trim
            continue
        }

        if ($trim -match '^namespace\s+([A-Za-z0-9_.]+)') {
            $out.Add("L$($i+1): namespace $($Matches[1])")
            $pendingAttr = ''
        } elseif ($trim -match '^(public|internal)\s+(sealed\s+|abstract\s+|static\s+|partial\s+|readonly\s+|unsafe\s+)*(class|struct|record|interface|enum)\s+') {
            $sig = Collect-Signature $lines $i 6
            $prefix = if ($pendingAttr) { "$pendingAttr " } else { '' }
            $out.Add("L$($i+1): $prefix$sig")
            $pendingAttr = ''
        } elseif ($trim -match '^(public|internal|private)\s+static\s+extern\s+') {
            $sig = Collect-Signature $lines $i 16
            $prefix = if ($pendingAttr) { "$pendingAttr " } else { '' }
            $out.Add("L$($i+1):   $prefix$sig")
            $pendingAttr = ''
        } elseif ($trim -match '^(public|internal)\s+(static\s+|virtual\s+|override\s+|abstract\s+|async\s+|readonly\s+|new\s+|unsafe\s+|const\s+)*([A-Za-z0-9_<>,\.\[\]\?\(\)\s]+?)\s+([A-Za-z_][A-Za-z0-9_]*)\s*(\(|=>|\{|=|;)') {
            # Skip property getters/setters noise and control statements
            if ($trim -notmatch '\b(if|for|foreach|while|switch|catch|using|return)\b') {
                $sig = Collect-Signature $lines $i 10 -StopOnFatArrow
                $out.Add("L$($i+1):   $sig")
            }
            $pendingAttr = ''
        } elseif ($trim -and -not $trim.StartsWith('[')) {
            $pendingAttr = ''
        }
    }
    return $out
}

function Extract-TsApi([string]$fullPath) {
    $lines = Read-LinesUtf8 $fullPath
    $out = [Collections.Generic.List[string]]::new()
    for ($i = 0; $i -lt $lines.Length; $i++) {
        $trim = $lines[$i].Trim()
        if ($trim -match '^export\s+(default\s+)?(async\s+)?(function|class|interface|type|enum)\s+') {
            $sig = Collect-Signature $lines $i 12
            $out.Add("L$($i+1): $sig")
        } elseif ($trim -match '^export\s+(const|let)\s+([A-Za-z0-9_]+(\s*:\s*[^=]+)?)') {
            $sig = "export $($Matches[1]) $($Matches[2].Trim())"
            $out.Add("L$($i+1): $sig")
        } elseif ($trim -match '^export\s+\{') {
            $sig = Collect-Signature $lines $i 6 -KeepBraces
            $out.Add("L$($i+1): $sig")
        }
    }
    return $out
}

# ---------------------------------------------------------------------------
# 03-public-api.md
# ---------------------------------------------------------------------------
function Build-PublicApiMd($infos) {
    $sb = [Text.StringBuilder]::new()
    [void]$sb.AppendLine('# Public API & Module Surface (Bodies Stripped)')
    [void]$sb.AppendLine('')

    # Rust (exclude test modules)
    [void]$sb.AppendLine('## Rust')
    [void]$sb.AppendLine('')
    foreach ($info in ($infos | Where-Object {
        $_.Ext -eq '.rs' -and $_.Rel -notmatch '(^|/)tests/' -and $_.Rel -notmatch '/tests\.rs$'
    })) {
        $sigs = Extract-RustApi $info.Full
        if ($sigs.Count -eq 0) { continue }
        [void]$sb.AppendLine("### ``$($info.Rel)`` ($($info.Lines) lines)")
        [void]$sb.AppendLine('```rust')
        foreach ($s in $sigs) { [void]$sb.AppendLine($s) }
        [void]$sb.AppendLine('```')
        [void]$sb.AppendLine('')
    }

    # C#
    [void]$sb.AppendLine('## C#')
    [void]$sb.AppendLine('')
    foreach ($info in ($infos | Where-Object { $_.Ext -eq '.cs' })) {
        $sigs = Extract-CSharpApi $info.Full
        if ($sigs.Count -eq 0) { continue }
        [void]$sb.AppendLine("### ``$($info.Rel)`` ($($info.Lines) lines)")
        [void]$sb.AppendLine('```csharp')
        foreach ($s in $sigs) { [void]$sb.AppendLine($s) }
        [void]$sb.AppendLine('```')
        [void]$sb.AppendLine('')
    }

    # TypeScript / JS (exclude test directories)
    [void]$sb.AppendLine('## TypeScript / JavaScript')
    [void]$sb.AppendLine('')
    foreach ($info in ($infos | Where-Object {
        ($_.Ext -eq '.ts' -or $_.Ext -eq '.mjs' -or $_.Ext -eq '.js') -and $_.Rel -notmatch '(^|/)tests/'
    })) {
        $sigs = Extract-TsApi $info.Full
        if ($sigs.Count -eq 0) { continue }
        [void]$sb.AppendLine("### ``$($info.Rel)`` ($($info.Lines) lines)")
        [void]$sb.AppendLine('```ts')
        foreach ($s in $sigs) { [void]$sb.AppendLine($s) }
        [void]$sb.AppendLine('```')
        [void]$sb.AppendLine('')
    }

    return $sb.ToString()
}

# ---------------------------------------------------------------------------
# 04-ffi-boundary.md
# ---------------------------------------------------------------------------
function Build-FfiBoundaryMd($infos) {
    $sb = [Text.StringBuilder]::new()
    [void]$sb.AppendLine('# FFI / Interop Boundary (Rust <-> C# / WASM)')
    [void]$sb.AppendLine('')

    [void]$sb.AppendLine('## Rust Exports (`extern "C"`, `repr(C)`, `wasm_bindgen`)')
    [void]$sb.AppendLine('')
    foreach ($info in ($infos | Where-Object { $_.Ext -eq '.rs' })) {
        $lines = Read-LinesUtf8 $info.Full
        $hits = [Collections.Generic.List[string]]::new()
        for ($i = 0; $i -lt $lines.Length; $i++) {
            $t = $lines[$i].Trim()
            if ($t -match '^#\[(repr\(C\)|unsafe\(no_mangle\)|no_mangle|wasm_bindgen.*)\]') {
                $next = ''
                for ($k = $i + 1; $k -lt [Math]::Min($lines.Length, $i + 5); $k++) {
                    $nt = $lines[$k].Trim()
                    if ($nt -and -not $nt.StartsWith('#[') -and -not $nt.StartsWith('//')) {
                        $next = Collect-Signature $lines $k 20
                        break
                    }
                }
                $hits.Add("L$($i+1): $t -> $next")
            }
        }
        if ($hits.Count -gt 0) {
            [void]$sb.AppendLine("### ``$($info.Rel)``")
            [void]$sb.AppendLine('```rust')
            foreach ($h in $hits) { [void]$sb.AppendLine($h) }
            [void]$sb.AppendLine('```')
            [void]$sb.AppendLine('')
        }
    }

    [void]$sb.AppendLine('## C# Imports (`DllImport`, `StructLayout`)')
    [void]$sb.AppendLine('')
    foreach ($info in ($infos | Where-Object { $_.Ext -eq '.cs' })) {
        $lines = Read-LinesUtf8 $info.Full
        $hits = [Collections.Generic.List[string]]::new()
        for ($i = 0; $i -lt $lines.Length; $i++) {
            $t = $lines[$i].Trim()
            if ($t -match '^\[(DllImport|StructLayout)\b') {
                $next = ''
                for ($k = $i + 1; $k -lt [Math]::Min($lines.Length, $i + 5); $k++) {
                    $nt = $lines[$k].Trim()
                    if ($nt -and -not $nt.StartsWith('[') -and -not $nt.StartsWith('//')) {
                        $next = Collect-Signature $lines $k 20
                        break
                    }
                }
                $hits.Add("L$($i+1): $t -> $next")
            }
        }
        if ($hits.Count -gt 0) {
            [void]$sb.AppendLine("### ``$($info.Rel)``")
            [void]$sb.AppendLine('```csharp')
            foreach ($h in $hits) { [void]$sb.AppendLine($h) }
            [void]$sb.AppendLine('```')
            [void]$sb.AppendLine('')
        }
    }

    return $sb.ToString()
}

# ---------------------------------------------------------------------------
# 05-tests.md
# ---------------------------------------------------------------------------
function Build-TestsMd($infos) {
    $sb = [Text.StringBuilder]::new()
    [void]$sb.AppendLine('# Test Inventory (Names Only)')
    [void]$sb.AppendLine('')

    [void]$sb.AppendLine('## Rust Tests (`#[test]`)')
    [void]$sb.AppendLine('')
    foreach ($info in ($infos | Where-Object { $_.Ext -eq '.rs' })) {
        $lines = Read-LinesUtf8 $info.Full
        $hits = [Collections.Generic.List[string]]::new()
        for ($i = 0; $i -lt $lines.Length; $i++) {
            if ($lines[$i].Trim() -match '^#\[(tokio::)?test\]') {
                for ($k = $i + 1; $k -lt [Math]::Min($lines.Length, $i + 6); $k++) {
                    if ($lines[$k].Trim() -match '^(async\s+)?fn\s+([A-Za-z0-9_]+)') {
                        $hits.Add("- ``$($Matches[2])`` (L$($k+1))")
                        break
                    }
                }
            }
        }
        if ($hits.Count -gt 0) {
            [void]$sb.AppendLine("### ``$($info.Rel)`` ($($hits.Count))")
            foreach ($h in $hits) { [void]$sb.AppendLine($h) }
            [void]$sb.AppendLine('')
        }
    }

    [void]$sb.AppendLine('## Web Tests (`test(...)`)')
    [void]$sb.AppendLine('')
    foreach ($info in ($infos | Where-Object { $_.Rel -match '\.test\.(m?js|ts)$' })) {
        $lines = Read-LinesUtf8 $info.Full
        $hits = [Collections.Generic.List[string]]::new()
        for ($i = 0; $i -lt $lines.Length; $i++) {
            if ($lines[$i] -match "\btest\(\s*['""`]([^'""`]+)['""`]") {
                $hits.Add("- $($Matches[1]) (L$($i+1))")
            }
        }
        if ($hits.Count -gt 0) {
            [void]$sb.AppendLine("### ``$($info.Rel)`` ($($hits.Count))")
            foreach ($h in $hits) { [void]$sb.AppendLine($h) }
            [void]$sb.AppendLine('')
        }
    }

    return $sb.ToString()
}

# ---------------------------------------------------------------------------
# 00-summary.md
# ---------------------------------------------------------------------------
function Build-SummaryMd($infos) {
    $branch = (& git -C $root rev-parse --abbrev-ref HEAD).Trim()
    $head = (& git -C $root rev-parse --short HEAD).Trim()
    $dirtyCount = @(& git -C $root status --porcelain).Count
    $recentLog = & git -C $root log -n 20 --oneline
    $now = (Get-Date).ToString('yyyy-MM-dd HH:mm:ss zzz')

    $sb = [Text.StringBuilder]::new()
    [void]$sb.AppendLine('# ScriptSaber Repository Overview Snapshot')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine("- Generated: ``$now``")
    [void]$sb.AppendLine("- Git: ``$branch`` @ ``$head`` (working tree changes: $dirtyCount)")
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('## Snapshot Files')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('- `00-summary.md`: This summary, area breakdown, largest files, recent git log')
    [void]$sb.AppendLine('- `01-tree.txt`: Repository file tree with line counts')
    [void]$sb.AppendLine('- `02-dependencies.md`: Cargo.toml, .csproj, package.json dependency summary')
    [void]$sb.AppendLine('- `03-public-api.md`: Public symbols & module signatures (function bodies stripped)')
    [void]$sb.AppendLine('- `04-ffi-boundary.md`: Rust <-> C# / WASM interop boundary declarations')
    [void]$sb.AppendLine('- `05-tests.md`: Test inventory (test names only)')
    if (-not $NoDocs) {
        [void]$sb.AppendLine('- `docs/`: Copied contract & design docs (`AGENTS.md`, `README.md`, `docs/**/*.md`)')
    }
    [void]$sb.AppendLine('')

    # Area breakdown
    [void]$sb.AppendLine('## Area Breakdown')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('| Area | Files | Text Lines |')
    [void]$sb.AppendLine('| --- | ---: | ---: |')
    $groups = $infos | Group-Object Area | Sort-Object Name
    foreach ($g in $groups) {
        $sum = ($g.Group | Where-Object { $_.Lines -ge 0 } | Measure-Object -Property Lines -Sum).Sum
        if (-not $sum) { $sum = 0 }
        [void]$sb.AppendLine("| $($g.Name) | $($g.Count) | $sum |")
    }
    [void]$sb.AppendLine('')

    # Largest source files Top 20
    [void]$sb.AppendLine('## Largest Source Files (Top 20)')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('| Lines | Area | Path |')
    [void]$sb.AppendLine('| ---: | --- | --- |')
    $codeExts = @('.rs', '.cs', '.cpp', '.h', '.ts', '.js', '.mjs', '.ps1', '.shader', '.hlsl')
    $top = $infos | Where-Object { $codeExts -contains $_.Ext -and $_.Lines -gt 0 } |
        Sort-Object Lines -Descending | Select-Object -First 20
    foreach ($t in $top) {
        [void]$sb.AppendLine("| $($t.Lines) | $($t.Area) | ``$($t.Rel)`` |")
    }
    [void]$sb.AppendLine('')

    # Recent commits
    [void]$sb.AppendLine('## Recent Commits (Last 20)')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('```text')
    foreach ($l in $recentLog) { [void]$sb.AppendLine($l) }
    [void]$sb.AppendLine('```')
    [void]$sb.AppendLine('')

    return $sb.ToString()
}

# ---------------------------------------------------------------------------
# Write all outputs
# ---------------------------------------------------------------------------
Write-Utf8 (Join-Path $OutDir '00-summary.md') (Build-SummaryMd $fileInfos)
Write-Utf8 (Join-Path $OutDir '01-tree.txt') (Build-TreeText $fileInfos)
Write-Utf8 (Join-Path $OutDir '02-dependencies.md') (Build-DependenciesMd $fileInfos)
Write-Utf8 (Join-Path $OutDir '03-public-api.md') (Build-PublicApiMd $fileInfos)
Write-Utf8 (Join-Path $OutDir '04-ffi-boundary.md') (Build-FfiBoundaryMd $fileInfos)
Write-Utf8 (Join-Path $OutDir '05-tests.md') (Build-TestsMd $fileInfos)

if (-not $NoDocs) {
    $docsOut = Join-Path $OutDir 'docs'
    if ([IO.Directory]::Exists($docsOut)) {
        [IO.Directory]::Delete($docsOut, $true)
    }
    [void][IO.Directory]::CreateDirectory($docsOut)
    foreach ($doc in @('AGENTS.md', 'README.md')) {
        $src = Join-Path $root $doc
        if ([IO.File]::Exists($src)) {
            [IO.File]::Copy($src, (Join-Path $docsOut $doc), $true)
        }
    }
    $docsSrc = Join-Path $root 'docs'
    if ([IO.Directory]::Exists($docsSrc)) {
        foreach ($f in [IO.Directory]::GetFiles($docsSrc, '*.md', [IO.SearchOption]::AllDirectories)) {
            $relDoc = $f.Substring($docsSrc.Length).TrimStart('\', '/')
            $dest = Join-Path $docsOut $relDoc
            [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest))
            [IO.File]::Copy($f, $dest, $true)
        }
    }
}

Write-Output "Overview snapshot written to: $OutDir"
