param([switch]$Strict)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$budget = 200000
$warningThreshold = 160000
$exceptions = @{
    'crates/lang' = @{ Limit = 300000; Reason = 'Parser を共有する一体の再帰下降解析で、分割すると公開面が広がるため' }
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
                $item
            }
        }
    }
}

function Measure-Unit($unit, $body, $tests) {
    $bodyBytes = [long]($body | Measure-Object -Property Length -Sum).Sum
    $testBytes = [long]($tests | Measure-Object -Property Length -Sum).Sum
    $total = $bodyBytes + $testBytes
    $exception = $exceptions[$unit]
    $limit = if ($exception) { $exception.Limit } else { $budget }
    $status = if ($total -gt $limit) { 'over' }
        elseif ($total -gt $budget) { 'exception' }
        elseif ($total -ge $warningThreshold) { 'warn' }
        else { 'ok' }

    [pscustomobject]@{
        Unit = $unit
        Body = $bodyBytes
        Tests = $testBytes
        Total = $total
        Limit = $limit
        Status = $status
    }
}

$rows = @(
    foreach ($crate in Get-ChildItem -LiteralPath (Join-Path $root 'crates') -Directory | Sort-Object Name) {
        if (Test-Path -LiteralPath (Join-Path $crate.FullName 'Cargo.toml') -PathType Leaf) {
            $body = Get-SourceFiles (Join-Path $crate.FullName 'src') '.rs'
            $tests = @(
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

$rows | Format-Table -AutoSize
foreach ($row in $rows) {
    if ($row.Status -in 'warn', 'over') {
        Write-Warning "$($row.Unit): $($row.Status) ($($row.Total) / $($row.Limit) bytes)"
    } elseif ($row.Status -eq 'exception') {
        Write-Warning "$($row.Unit): exception ($($exceptions[$row.Unit].Reason))"
    }
}
if ($Strict -and ($rows.Status -contains 'over')) { exit 1 }
exit 0
