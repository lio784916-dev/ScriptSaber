[CmdletBinding()]
param(
    [string] $ManifestPath,
    [switch] $PassThru
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (!$ManifestPath) { $ManifestPath = Join-Path $PSScriptRoot '../hosts/web/releases.json' }
$manifest = Get-Content -Raw -Encoding UTF8 -LiteralPath $ManifestPath | ConvertFrom-Json
$latest = @($manifest.releases | Where-Object { $_.version -ceq $manifest.latest })
if ($latest.Count -ne 1) { throw "Expected one release matching latest '$($manifest.latest)'." }
$release = $latest[0]
$version = $release.version
if ($version -cnotmatch '\A[0-9]+\.[0-9]+\.[0-9]+(?:[-+][0-9A-Za-z.+-]+)?\z' -or $release.tag -cne "v$version") {
    throw "Invalid release version '$version' or tag '$($release.tag)'."
}
if ($manifest.repository -notmatch '\A[\w.-]+/[\w.-]+\z') { throw 'Invalid repository.' }
if ($release.desktop.asset -cne "ScriptSaber-$version-Desktop-win-x64.zip") { throw 'Invalid Desktop ZIP name.' }

[xml] $profiles = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot '../mod/GameVersions.props')
$games = $profiles.SelectNodes('/Project/ItemGroup/ScriptSaberGameProfile')
if (!$games.Count -or $release.mods.Count -ne $games.Count) { throw 'Incorrect number of Mod downloads.' }
$seen = @{}
foreach ($game in $games) {
    $id = $game.GetAttribute('Include')
    $mod = @($release.mods | Where-Object { $_.gameVersion -ceq $id })
    if ($seen.ContainsKey($id) -or $mod.Count -ne 1) { throw "Expected one Mod download for $id." }
    $seen[$id] = $true
    if ($mod[0].asset -cne "ScriptSaber-$version-BeatSaber-$id-win-x64.zip") { throw "Invalid Mod ZIP for $id." }
    $requirements = foreach ($name in 'BSIPA', 'BSML') {
        if ($game.GetAttribute($name) -cnotmatch '\A\^(\d+\.\d+\.\d+)\z') { throw "Unknown $name constraint for $id." }
        "$name $($Matches[1])+"
    }
    if (($mod[0].requirements -join ',') -cne ($requirements -join ',')) { throw "Incorrect Mod requirements for $id." }
}
if ($PassThru) { $manifest }
