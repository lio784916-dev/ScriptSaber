param([switch]$Strict)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$budget = 200000
$warningThreshold = 160000
$testBudget = 30000
$exceptions = @{
    'crates/lang' = @{ Limit = 300000; Reason = 'Parser を共有する一体の再帰下降解析で、分割すると公開面が広がるため' }
}
$bodyRatchets = @{
    'mod/ScriptSaber.TestHarness' = @{ Limit = 332198; Reason = 'TestHarness 直下の検査を分割するまで' }
}
foreach ($unit in $exceptions.Keys) {
    $exception = $exceptions[$unit]
    if ($exception.Limit -le $budget -or $exception.Limit -gt 300000 -or
        [string]::IsNullOrWhiteSpace($exception.Reason)) {
        throw "Invalid budget exception for $unit. Set a limit above $budget and at most 300000, with a reason."
    }
}

function Get-SourceFiles($path, $extensions, $exclude = @()) {
    if (Test-Path -LiteralPath $path -PathType Container) {
        foreach ($item in Get-ChildItem -LiteralPath $path) {
            if ($item.PSIsContainer) {
                if ($item.Name -notin $exclude) {
                    Get-SourceFiles $item.FullName $extensions $exclude
                }
            } elseif ($item.Extension -in $extensions -and $item.Name -notlike '*.g.cs' -and
                $item.Name -notlike '*.generated.*') {
                # Windows と CI で同じ上限を使うため、CRLF は LF として数える。
                $crlfCount = [regex]::Matches([IO.File]::ReadAllText($item.FullName), '\r\n').Count
                [pscustomobject]@{
                    Name = $item.Name
                    Path = $item.FullName.Substring($root.Length + 1).Replace('\', '/')
                    Bytes = $item.Length - $crlfCount
                }
            }
        }
    }
}

function Measure-Unit($unit, $body, $tests) {
    $bodyBytes = [long]($body | Measure-Object -Property Bytes -Sum).Sum
    $testBytes = [long]($tests | Measure-Object -Property Bytes -Sum).Sum
    $maxTest = $tests | Sort-Object -Property @{ Expression = 'Bytes'; Descending = $true }, Path | Select-Object -First 1

    $bodyOverride = $bodyRatchets[$unit]
    if (-not $bodyOverride) { $bodyOverride = $exceptions[$unit] }
    $bodyLimit = if ($bodyOverride) { $bodyOverride.Limit } else { $budget }
    $bodyStatus = if ($bodyBytes -gt $bodyLimit) { 'over' }
        elseif ($bodyBytes -gt $budget -and $bodyRatchets[$unit]) { 'ratchet' }
        elseif ($bodyBytes -gt $budget) { 'exception' }
        elseif ($bodyBytes -ge $warningThreshold) { 'warn' }
        else { 'ok' }

    $testIssues = @(foreach ($test in $tests) {
        if ($test.Bytes -le $testBudget) { continue }
        [pscustomobject]@{
            Path = $test.Path
            Bytes = $test.Bytes
            Limit = $testBudget
        }
    })
    $status = if ($testIssues.Count -gt 0) { 'over' }
        elseif ($bodyStatus -ne 'ok') { $bodyStatus }
        else { 'ok' }

    [pscustomobject]@{
        Unit = $unit
        Body = $bodyBytes
        Tests = $testBytes
        MaxTest = [long]$maxTest.Bytes
        MaxTestFile = if ($maxTest) { $maxTest.Path.Substring($unit.Length + 1) } else { '-' }
        BodyLimit = $bodyLimit
        Status = $status
        BodyStatus = $bodyStatus
        BodyReason = $bodyOverride.Reason
        TestIssues = $testIssues
    }
}

$modUnit = 'mod/ScriptSaber'
$modExtensions = @('.cs', '.shader')
$modExclude = @('bin', 'obj')
$modBody = Get-SourceFiles (Join-Path $root $modUnit) $modExtensions $modExclude
$modFeatures = 'Sabers', 'Viewer'

function Find-ModDependencyViolations($files) {
    # C# 8 のコメントとリテラルを空白で伏せ、診断用に行位置を保つ。
    $nonCode = @'
//[^\r\n]*|/\*[\s\S]*?\*/|(?:\$@|@\$|@)"(?:""|[^"])*"|\$?"(?:\\.|[^"\\\r\n])*"|'(?:\\.|[^'\\\r\n])*'
'@
    $reference = '(?<![\w.])(?:ScriptSaber\s*\.\s*(?<feature>Sabers|Viewer)\b|(?<feature>Sabers|Viewer)(?=\s*\.))'
    foreach ($file in $files) {
        if ($file.Path -cnotmatch '^mod/ScriptSaber/(Host|Interop|Unity|Sabers)/.+\.cs$') { continue }
        $folder = $Matches[1]
        $source = [IO.File]::ReadAllText((Join-Path $root $file.Path))
        $code = [regex]::Replace($source, $nonCode.Trim(), { param($match) $match.Value -replace '[^\r\n]', ' ' })
        foreach ($use in [regex]::Matches($code, $reference)) {
            $feature = $use.Groups['feature'].Value
            if ($folder -ceq $feature) { continue }
            $line = [regex]::Matches($code.Substring(0, $use.Index), '\n').Count + 1
            "$($file.Path):${line}: $folder must not reference ScriptSaber.$feature"
        }
    }
}

$rows = @(
    foreach ($crate in Get-ChildItem -LiteralPath (Join-Path $root 'crates') -Directory | Sort-Object Name) {
        if (Test-Path -LiteralPath (Join-Path $crate.FullName 'Cargo.toml') -PathType Leaf) {
            $src = Get-SourceFiles (Join-Path $crate.FullName 'src') '.rs'
            $testPattern = '^crates/[^/]+/src/(.*/)?tests(\.rs$|/)'
            $body = $src | Where-Object Path -notmatch $testPattern
            $tests = @(
                $src | Where-Object Path -match $testPattern
                Get-SourceFiles (Join-Path $crate.FullName 'tests') '.rs'
                Get-SourceFiles (Join-Path $crate.FullName 'benches') '.rs'
            )
            Measure-Unit "crates/$($crate.Name)" $body $tests
        }
    }
    Measure-Unit $modUnit ($modBody | Where-Object Path -NotMatch "^$modUnit/($($modFeatures -join '|'))/")
    foreach ($feature in $modFeatures) {
        $unit = "$modUnit/$feature"
        Measure-Unit $unit ($modBody | Where-Object Path -Like "$unit/*")
    }
    $harnessUnit = 'mod/ScriptSaber.TestHarness'
    $harnessBody = Get-SourceFiles (Join-Path $root $harnessUnit) $modExtensions $modExclude
    Measure-Unit $harnessUnit ($harnessBody | Where-Object Path -NotMatch "^$harnessUnit/(Execution|Observation)/")
    Measure-Unit "$harnessUnit/Execution" ($harnessBody | Where-Object Path -Match "^$harnessUnit/Execution/(?!Contracts/)")
    foreach ($folder in 'Execution/Contracts', 'Observation') {
        $unit = "$harnessUnit/$folder"
        Measure-Unit $unit ($harnessBody | Where-Object Path -Like "$unit/*")
    }

    $unit = 'mod/InteropSmoke'
    Measure-Unit $unit (Get-SourceFiles (Join-Path $root $unit) $modExtensions $modExclude)

    $web = Join-Path $root 'hosts/web'
    $webExtensions = @('.js', '.mjs', '.html', '.css')
    $webExclude = @('node_modules', 'dist', 'test-results', 'playwright-report')
    $body = Get-SourceFiles $web $webExtensions ($webExclude + 'tests')
    $tests = Get-SourceFiles (Join-Path $web 'tests') $webExtensions $webExclude
    Measure-Unit 'hosts/web' $body $tests

    $desktop = Get-SourceFiles (Join-Path $root 'hosts/desktop') @('.cpp', '.h', '.hlsl', '.ps1')
    Measure-Unit 'hosts/desktop' ($desktop | Where-Object Name -ne 'Test.ps1') ($desktop | Where-Object Name -eq 'Test.ps1')
)

$rows | Format-Table Unit, Body, Tests, MaxTest, BodyLimit, Status, MaxTestFile -AutoSize | Out-String -Width 160
foreach ($row in $rows) {
    if ($row.BodyStatus -ne 'ok') {
        $reason = if ($row.BodyReason) { "; $($row.BodyReason)" }
        Write-Warning "$($row.Unit) body: $($row.BodyStatus) ($($row.Body) / $($row.BodyLimit) bytes$reason)"
    }
    foreach ($test in $row.TestIssues) {
        Write-Warning "$($test.Path): over ($($test.Bytes) / $($test.Limit) bytes)"
    }
}
$dependencyViolations = @(Find-ModDependencyViolations $modBody)
foreach ($violation in $dependencyViolations) { Write-Warning $violation }
if ($Strict -and ($rows.Status -contains 'over' -or $dependencyViolations.Count -gt 0)) { exit 1 }
exit 0
