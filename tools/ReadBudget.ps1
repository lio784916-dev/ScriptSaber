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
    'crates/app' = @{ Limit = 356778; Reason = 'App の責務分割まで' }
    'mod/ScriptSaber' = @{ Limit = 234921; Reason = 'PC Mod 本体の分割まで' }
    'mod/ScriptSaber.TestHarness' = @{ Limit = 368032; Reason = 'TestHarness 本体の分割まで' }
}
$testRatchets = @{
    'crates/app/src/tests.rs' = @{ Limit = 111483; Reason = 'アプリのテストファイルの分割まで' }
    'crates/app/src/studio/tests.rs' = @{ Limit = 105803; Reason = 'Studio のテストファイルの分割まで' }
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
            } elseif ($item.Extension -in $extensions) {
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
        $ratchet = $testRatchets[$test.Path]
        $limit = if ($ratchet) { $ratchet.Limit } else { $testBudget }
        [pscustomobject]@{
            Path = $test.Path
            Bytes = $test.Bytes
            Limit = $limit
            Reason = $ratchet.Reason
            Status = if ($test.Bytes -gt $limit) { 'over' } else { 'ratchet' }
        }
    })
    $status = if ($testIssues.Status -contains 'over') { 'over' }
        elseif ($bodyStatus -ne 'ok') { $bodyStatus }
        elseif ($testIssues.Status -contains 'ratchet') { 'ratchet' }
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
    foreach ($unit in 'mod/ScriptSaber', 'mod/ScriptSaber.TestHarness', 'mod/InteropSmoke') {
        $body = Get-SourceFiles (Join-Path $root $unit) @('.cs', '.shader') @('bin', 'obj')
        Measure-Unit $unit $body
    }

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
        $reason = if ($test.Reason) { "; $($test.Reason)" }
        Write-Warning "$($test.Path): $($test.Status) ($($test.Bytes) / $($test.Limit) bytes$reason)"
    }
}
if ($Strict -and ($rows.Status -contains 'over')) { exit 1 }
exit 0
