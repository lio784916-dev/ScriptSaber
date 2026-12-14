[CmdletBinding()]
param(
    [switch] $Publish,
    [hashtable] $GameDir = @{}
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Assert-ReleaseSet($Label, [string[]] $Expected, [string[]] $Actual) {
    $missing = @($Expected | Where-Object { $_ -cnotin $Actual })
    $extra = @($Actual | Where-Object { $_ -cnotin $Expected })
    if ($missing.Count -or $extra.Count) {
        throw "${Label}: missing [$($missing -join ', ')], unexpected [$($extra -join ', ')]."
    }
}

function Get-ReleaseGitWarnings($Tag) {
    $status = @(& git --no-optional-locks -c core.fsmonitor=false status --porcelain --untracked-files=all)
    if ($LASTEXITCODE -ne 0) { throw "git status failed ($LASTEXITCODE)." }
    if ($status.Count) { 'The working tree must be clean, including untracked files.' }

    $head = & git rev-parse --verify HEAD
    if ($LASTEXITCODE -ne 0) { throw "Could not resolve HEAD ($LASTEXITCODE)." }
    $tagCommit = & git rev-parse --quiet --verify "refs/tags/$Tag^{commit}"
    if ($LASTEXITCODE -ne 0 -or $tagCommit -cne $head) {
        "Local tag '$Tag' must point to HEAD."
    }
}

function Assert-ReleaseZip($Path, [string[]] $Required, $NativeEntry, $NativeHash) {
    $zip = [IO.Compression.ZipFile]::OpenRead($Path)
    try {
        $entries = @{}
        foreach ($entry in $zip.Entries) {
            $name = $entry.FullName.Replace('\', '/')
            if ($name.EndsWith('/')) { continue }
            if ($entries.ContainsKey($name)) { throw "'$Path' has duplicate entry '$name'." }
            $entries.Add($name, $entry)
        }
        foreach ($name in $Required) {
            if ($name -cnotin $entries.Keys) { throw "'$Path' is missing '$name'." }
        }
        if ($NativeEntry -ceq 'scriptsaber.dll' -and $zip.Entries.Count -ne $Required.Count) {
            throw "'$Path' must contain only the two desktop files at its root."
        }
        $stream = $entries[$NativeEntry].Open()
        try {
            $hash = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash.ToLowerInvariant()
            if ($hash -cne $NativeHash) {
                throw "'$Path' entry '$NativeEntry' has SHA-256 $hash, expected $NativeHash."
            }
        } finally {
            $stream.Dispose()
        }
    } finally {
        $zip.Dispose()
    }
}

function Write-ReleaseFiles($OutputDir, $Release, $NativePath) {
    $expected = @($Release.mods.asset) + $Release.desktop.asset
    $names = @(Get-ChildItem -LiteralPath $OutputDir -File -Filter '*.zip' | ForEach-Object Name)
    Assert-ReleaseSet 'ZIP names' $expected $names
    [Array]::Sort($names, [StringComparer]::Ordinal)

    $nativeHash = (Get-FileHash -LiteralPath $NativePath -Algorithm SHA256).Hash.ToLowerInvariant()
    $modEntries = @(
        'Plugins/ScriptSaber.dll', 'Libs/Native/scriptsaber.dll',
        'UserData/ScriptSaber/LICENSE', 'UserData/ScriptSaber/OFL-1.1.txt'
    )
    foreach ($mod in $Release.mods) {
        Assert-ReleaseZip (Join-Path $OutputDir $mod.asset) $modEntries 'Libs/Native/scriptsaber.dll' $nativeHash
    }
    Assert-ReleaseZip (Join-Path $OutputDir $Release.desktop.asset) @('ScriptSaber.exe', 'scriptsaber.dll') 'scriptsaber.dll' $nativeHash

    $checksums = foreach ($name in $names) {
        $hash = (Get-FileHash -LiteralPath (Join-Path $OutputDir $name) -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $name"
    }
    $utf8 = [Text.UTF8Encoding]::new($false)
    $sumsPath = Join-Path $OutputDir 'SHA256SUMS.txt'
    [IO.File]::WriteAllText($sumsPath, ($checksums -join "`n") + "`n", $utf8)

    $notes = @(
        '## English'
        ''
        $Release.notes.en | ForEach-Object { "- $_" }
        ''
        '## Japanese'
        ''
        $Release.notes.ja | ForEach-Object { "- $_" }
        ''
        '## Beat Saber PC Mod'
        ''
        foreach ($mod in $Release.mods) {
            '- Beat Saber {0}: `{1}` ({2})' -f $mod.gameVersion, $mod.asset, ($mod.requirements -join ', ')
        }
    )
    [IO.File]::WriteAllText((Join-Path $OutputDir 'release-notes.md'), ($notes -join "`n") + "`n", $utf8)

    Write-Host "ZIP names, required entries and native DLL SHA-256 verified ($nativeHash)."
    $checksums | ForEach-Object { Write-Host $_ }
    $sumsHash = (Get-FileHash -LiteralPath $sumsPath -Algorithm SHA256).Hash.ToLowerInvariant()
    Write-Host "$sumsHash  SHA256SUMS.txt"
    $names + 'SHA256SUMS.txt'
}

$root = Split-Path $PSScriptRoot -Parent
Push-Location $root
try {
    $manifest = Get-Content -Raw -Encoding UTF8 -LiteralPath 'hosts/web/releases.json' | ConvertFrom-Json
    $latest = @($manifest.releases | Where-Object { $_.version -ceq $manifest.latest })
    if ($latest.Count -ne 1) { throw "Expected one release matching latest '$($manifest.latest)'." }
    $release = $latest[0]
    $version = $release.version
    $tag = $release.tag
    $repository = $manifest.repository
    if ($version -cnotmatch '\A[0-9]+\.[0-9]+\.[0-9]+(?:[-+][0-9A-Za-z.+-]+)?\z' -or $tag -cne "v$version") {
        throw "Invalid release version '$version' or tag '$tag'."
    }
    if ($repository -notmatch '\A[\w.-]+/[\w.-]+\z') { throw "Invalid repository '$repository'." }

    [xml] $profiles = Get-Content -Raw -LiteralPath 'mod/GameVersions.props'
    $gameVersions = @($profiles.SelectNodes('/Project/ItemGroup/ScriptSaberGameProfile') | ForEach-Object { $_.GetAttribute('Include') })
    Assert-ReleaseSet 'Game versions' $gameVersions @($release.mods.gameVersion)
    if (@($gameVersions | Sort-Object -Unique).Count -ne $gameVersions.Count -or $release.mods.Count -ne $gameVersions.Count) {
        throw 'Game versions must be unique in GameVersions.props and releases.json.'
    }
    foreach ($key in $GameDir.Keys) {
        if ($key -cnotin $gameVersions) { throw "Unknown game version in -GameDir: '$key'." }
    }

    $warnings = @(Get-ReleaseGitWarnings $tag)
    $gh = Get-Command gh -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if (!$gh) { $warnings += 'gh must be on PATH.' }
    if ($Publish -and $warnings.Count) { throw ($warnings -join ' ') }
    $warnings | ForEach-Object { Write-Warning $_ }

    $gamePaths = @{}
    foreach ($gameVersion in $gameVersions) {
        $path = "target/harness/$gameVersion"
        if ($GameDir.ContainsKey($gameVersion)) { $path = $GameDir[$gameVersion] }
        if (!$path -or !(Test-Path -LiteralPath $path -PathType Container)) {
            throw "Game directory for Beat Saber $gameVersion does not exist: '$path'."
        }
        $gamePaths[$gameVersion] = (Resolve-Path -LiteralPath $path).Path
    }

    $outputDir = Join-Path $root "target/release/$version/$([Guid]::NewGuid().ToString('N'))"
    $null = [IO.Directory]::CreateDirectory($outputDir)
    foreach ($mod in $release.mods) {
        # PackMod also forwards cargo stdout. Its last output is the ZIP path.
        $package = @(& (Join-Path $PSScriptRoot 'PackMod.ps1') -BeatSaberDir $gamePaths[$mod.gameVersion])[-1]
        if ([IO.Path]::GetFileName($package) -cne $mod.asset) {
            throw "Beat Saber $($mod.gameVersion): expected '$($mod.asset)', got '$package'."
        }
        [IO.File]::Copy($package, (Join-Path $outputDir $mod.asset))
    }

    & (Join-Path $PSHOME 'powershell.exe') -NoProfile -NonInteractive -ExecutionPolicy Bypass -File (Join-Path $root 'hosts/desktop/Build.ps1')
    if ($LASTEXITCODE -ne 0) { throw "Desktop build failed ($LASTEXITCODE)." }
    Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
    $desktopZip = Join-Path $outputDir "ScriptSaber-$version-Desktop-win-x64.zip"
    $zip = [IO.Compression.ZipFile]::Open($desktopZip, [IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($name in @('ScriptSaber.exe', 'scriptsaber.dll')) {
            $null = [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, (Join-Path $root "target/desktop/$name"), $name)
        }
    } finally {
        $zip.Dispose()
    }

    Write-Host "ScriptSaber $version ($tag)"
    Write-Host "Output: $outputDir"
    $assets = @(Write-ReleaseFiles $outputDir $release (Join-Path $root 'target/x86_64-pc-windows-msvc/release/scriptsaber.dll'))
    $assetPaths = @($assets | ForEach-Object { Join-Path $outputDir $_ })
    $ghArgs = @('release', 'create', $tag) + $assetPaths + @(
        '--repo', $repository, '--draft', '--verify-tag', '--title', "ScriptSaber $tag",
        '--notes-file', (Join-Path $outputDir 'release-notes.md')
    )
    if (!$Publish) {
        $command = foreach ($argument in $ghArgs) {
            if ($argument -match '\A[\w./-]+\z') { $argument }
            else { "'" + $argument.Replace("'", "''") + "'" }
        }
        Write-Host ('gh ' + ($command -join ' '))
        return
    }

    if ([Console]::IsInputRedirected) { throw 'Publishing requires interactive tag confirmation.' }
    $confirmation = Read-Host "Type $tag to create the GitHub release draft"
    if ($confirmation -cne $tag) { throw 'Tag confirmation did not match.' }
    & $gh.Source @ghArgs
    if ($LASTEXITCODE -ne 0) { throw "gh release create failed ($LASTEXITCODE)." }
} finally {
    Pop-Location
}
