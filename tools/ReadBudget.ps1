param(
    [switch]$Strict,
    [switch]$Json
)

$ErrorActionPreference = 'Stop'
if ($Json) {
    $utf8NoBom = [System.Text.UTF8Encoding]::new($false)
    try { [Console]::OutputEncoding = $utf8NoBom } catch {}
    $OutputEncoding = $utf8NoBom
}
$root = Split-Path -Parent $PSScriptRoot
$budget = 200000
$warningThreshold = 160000
$testBudget = 30000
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

    $bodyOverride = $exceptions[$unit]
    $bodyLimit = if ($bodyOverride) { $bodyOverride.Limit } else { $budget }
    $bodyStatus = if ($bodyBytes -gt $bodyLimit) { 'over' }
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
$modSeparateUnits = 'Sabers', 'Viewer', 'Game'

$modShared = 'Host', 'Interop', 'Unity', 'Game'
$modDependencies = @{
    '.' = $modShared + 'Sabers' + 'Viewer'
    'Host' = $modShared
    'Interop' = $modShared
    'Unity' = $modShared
    'Sabers' = $modShared
    'Viewer' = $modShared + 'Sabers'
    'Game' = @()
}

$harnessUnit = 'mod/ScriptSaber.TestHarness'
$harnessBody = Get-SourceFiles (Join-Path $root $harnessUnit) $modExtensions $modExclude
$harnessShared = 'Execution/Contracts', 'Observation', 'Game'
$harnessProbes = $harnessShared + 'Observation/Probes'
$harnessEvents = $harnessShared + @('Checks/Sabers', 'Checks/Events', 'Checks/Smoke')
$harnessDependencies = [ordered]@{
    '.' = @('Execution', 'Game')
    'Game' = @()
    'Execution' = $harnessShared + 'Checks/Sabers'
    'Execution/Smoke' = $harnessEvents + 'Execution'
    'Execution/Full' = $harnessEvents + @('Execution', 'Checks/Gameplay', 'Checks/Surface', 'Checks/Menu',
        'Checks/Handheld', 'Checks/Motion')
    'Execution/Contracts' = @('Game')
    'Observation' = @('Execution/Contracts', 'Game')
    'Observation/Probes' = $harnessShared
    'Checks/Gameplay' = $harnessShared + 'Checks/Trails'
    'Checks/Sabers' = $harnessShared
    'Checks/Trails' = $harnessShared + 'Checks/Sabers'
    'Checks/Surface' = $harnessProbes + 'Checks/Sabers'
    'Checks/Menu' = $harnessProbes + @('Checks/Gameplay', 'Checks/Handheld', 'Checks/Sabers', 'Checks/Surface', 'Checks/Events')
    'Checks/Handheld' = $harnessProbes + @('Checks/Gameplay', 'Checks/Sabers', 'Checks/Surface')
    'Checks/Smoke' = $harnessShared + @('Checks/Sabers', 'Checks/Trails')
    'Checks/Events' = $harnessShared + @('Checks/Sabers', 'Checks/Trails', 'Checks/Smoke')
    'Checks/Motion' = $harnessProbes + @('Checks/Gameplay', 'Checks/Sabers', 'Checks/Trails', 'Checks/Surface')
}

function Get-SourceFolder($path, $project) {
    $relative = $path.Substring($project.Length + 1)
    if ($relative -clike 'Game/*') { return 'Game' }
    $slash = $relative.LastIndexOf('/')
    if ($slash -lt 0) { return '.' }
    $relative.Substring(0, $slash)
}

function Find-UnregisteredFolders($path, $folders, $parent = '') {
    foreach ($item in Get-ChildItem -LiteralPath $path -Directory -Force) {
        if ($item.Name -in $modExclude) { continue }
        $folder = "$parent$($item.Name)"
        if ($folder -cnotin $folders) {
            "$harnessUnit/${folder}: unregistered folder"
            continue
        }
        # GameProfile.targets validates the versioned source layout inside Game.
        if ($folder -cne 'Game') { Find-UnregisteredFolders $item.FullName $folders "$folder/" }
    }
}

function Find-DependencyViolations($files, $project, $namespace, $dependencies, [switch]$ExactFolders) {
    # C# 8 のコメントとリテラルを空白で伏せ、診断用に行位置を保つ。
    $literal = @'
//[^\r\n]*|/\*[\s\S]*?\*/|@"(?:""|[^"])*"|"(?:\\.|[^"\\\r\n])*"|'(?:\\.|[^'\\\r\n])*'
'@
    $hole = '\{(?<expression>(?>(?:' + $literal.Trim() + '|[^{}""''/]+|/(?![/*])|\{(?<braces>)|\}(?<-braces>))*)(?(braces)(?!)))\}'
    $regular = '\$"(?:\\.|[^"\\{}\r\n]|\{\{|\}\}|' + $hole + ')*"'
    $verbatim = '(?:\$@|@\$)"(?:""|[^"{}]|\{\{|\}\}|' + $hole + ')*"'
    $nonCode = "$regular|$verbatim|$($literal.Trim())"
    function Get-CSharpCode([string]$text) {
        [regex]::Replace($text, $nonCode, {
            param($token)
            $masked = $token.Value -replace '[^\r\n]', ' '
            # 補間式だけを同じ位置へ戻す。式内にも文字列・コメントが現れる。
            foreach ($part in $token.Groups['expression'].Captures) {
                $start = $part.Index - $token.Index
                $masked = $masked.Remove($start, $part.Length).Insert($start, (Get-CSharpCode $part.Value))
            }
            $masked
        })
    }
    $prefix = [regex]::Escape($namespace).Replace('\.', '\s*\.\s*')
    $names = @{}
    $shortNames = @{}
    foreach ($target in $dependencies.Keys) {
        if ($target -eq '.') { continue }
        $name = $target.Replace('/', '.')
        $names[$name] = $target
        if ($target.Contains('/')) { $shortNames[($name -split '\.')[-1]] = $target }
    }
    $qualifier = ($names.Keys | Sort-Object Length -Descending | ForEach-Object {
        [regex]::Escape($_).Replace('\.', '\s*\.\s*')
    }) -join '|'
    $reference = "(?<![\w.])(?<!\.\s*)(?:$prefix\s*\.\s*(?<unit>$qualifier)\b|(?<unit>$qualifier)(?=\s*\.))" +
        "|\busing\s+(?:static\s+|@?\w+\s*=\s*)?(?<unit>$qualifier)(?=\s*;)"
    if ($shortNames.Count -gt 0) {
        $shortQualifier = $shortNames.Keys -join '|'
        $reference += "|\busing\s+(?:@?\w+\s*=\s*)?(?<shortUnit>$shortQualifier)(?=\s*;)"
    }

    # 短い修飾名は同名のプロパティと区別するため、参照先の型名と照合する。
    $sourceFiles = @(foreach ($file in $files) {
        if ($file.Path -cnotlike '*.cs') { continue }
        $folder = Get-SourceFolder $file.Path $project
        if (-not $ExactFolders) { $folder = ($folder -split '/')[0] }
        if ($folder -cnotin $dependencies.Keys) { continue }

        $source = [IO.File]::ReadAllText((Join-Path $root $file.Path))
        [pscustomobject]@{
            Path = $file.Path
            Folder = $folder
            Code = Get-CSharpCode $source
        }
    })
    $rootReference = $null
    if ($dependencies.Contains('Game')) {
        $rootTypes = @(foreach ($file in $sourceFiles) {
            if ($file.Folder -ne '.') { continue }
            foreach ($type in [regex]::Matches($file.Code, '\b(?:class|struct|enum|interface|record)\s+(\w+)')) {
                $type.Groups[1].Value
            }
        })
        if ($rootTypes.Count -gt 0) {
            $typePattern = ($rootTypes | Sort-Object -Unique) -join '|'
            $rootReference = "(?<![\w.])(?<!\.\s*)(?:$prefix\s*\.\s*)?(?:$typePattern)\b|\busing\s+$prefix\s*;"
        }
    }
    foreach ($short in $shortNames.Keys) {
        $types = @(foreach ($file in $sourceFiles) {
            if ($file.Folder -cne $shortNames[$short]) { continue }
            foreach ($type in [regex]::Matches($file.Code, '\b(?:class|struct|enum|interface)\s+(\w+)')) {
                $type.Groups[1].Value
            }
        })
        if ($types.Count -gt 0) {
            $typePattern = ($types | Sort-Object -Unique) -join '|'
            $reference += "|(?<![\w.])(?<!\.\s*)(?<shortUnit>$short)\s*\.\s*(?:$typePattern)\b"
        }
    }

    foreach ($file in $sourceFiles) {
        $folder = $file.Folder
        $code = $file.Code
        if ($folder -ceq 'Game' -and $rootReference) {
            foreach ($use in [regex]::Matches($code, $rootReference)) {
                $line = [regex]::Matches($code.Substring(0, $use.Index), '\n').Count + 1
                "$($file.Path):${line}: $folder must not reference the $namespace root"
            }
        }
        if ($ExactFolders) {
            $expectedNamespace = if ($folder -eq '.') { $namespace } else { "$namespace.$($folder.Replace('/', '.'))" }
            # The selected stage supplies the other half of HarnessRun.
            if ($file.Path -cin @("$harnessUnit/Execution/Full/HarnessRun.cs", "$harnessUnit/Execution/Smoke/HarnessRun.cs")) {
                $expectedNamespace = "$namespace.Execution"
            }
            $declared = [regex]::Matches($code, '\bnamespace\s+([\w.\s]+?)\s*[{;]')
            if ($declared.Count -ne 1 -or ($declared[0].Groups[1].Value -replace '\s', '') -cne $expectedNamespace) {
                "$($file.Path): expected namespace $expectedNamespace"
            }
        }
        foreach ($use in [regex]::Matches($code, $reference)) {
            if ($use.Groups['unit'].Success) {
                $target = $names[($use.Groups['unit'].Value -replace '\s', '')]
            } else {
                $target = $shortNames[$use.Groups['shortUnit'].Value]
            }
            if ($folder -ceq $target -or $target -cin $dependencies[$folder]) { continue }
            $line = [regex]::Matches($code.Substring(0, $use.Index), '\n').Count + 1
            "$($file.Path):${line}: $folder must not reference $namespace.$($target.Replace('/', '.'))"
        }
    }
}

$harnessSources = $harnessBody | Group-Object { Get-SourceFolder $_.Path $harnessUnit } -AsHashTable -AsString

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
    Measure-Unit $modUnit ($modBody | Where-Object Path -NotMatch "^$modUnit/($($modSeparateUnits -join '|'))/")
    foreach ($folder in $modSeparateUnits) {
        $unit = "$modUnit/$folder"
        Measure-Unit $unit ($modBody | Where-Object Path -Like "$unit/*")
    }
    foreach ($folder in $harnessDependencies.Keys) {
        $unit = if ($folder -eq '.') { $harnessUnit } else { "$harnessUnit/$folder" }
        Measure-Unit $unit $harnessSources[$folder]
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

$dependencyViolations = @(
    Find-DependencyViolations $modBody $modUnit 'ScriptSaber' $modDependencies
    Find-DependencyViolations $harnessBody $harnessUnit 'ScriptSaber.TestHarness' $harnessDependencies -ExactFolders
    Find-UnregisteredFolders (Join-Path $root $harnessUnit) (@($harnessDependencies.Keys) + 'Checks')
    foreach ($folder in $harnessSources.Keys) {
        if ($folder -cnotin $harnessDependencies.Keys) {
            foreach ($file in $harnessSources[$folder]) {
                "$($file.Path): source file outside a registered TestHarness unit"
            }
        }
    }
    foreach ($file in $harnessSources['.']) {
        if ($file.Name -cne 'HarnessPlugin.cs') {
            "$($file.Path): only HarnessPlugin.cs belongs at the TestHarness root"
        }
    }
)
$hasErrors = ($rows.Status -contains 'over') -or ($dependencyViolations.Count -gt 0)
if ($Json) {
    $payload = [ordered]@{
        budget = $budget
        warning_threshold = $warningThreshold
        test_budget = $testBudget
        ok = (-not $hasErrors)
        warn_count = @($rows | Where-Object { $_.Status -eq 'warn' }).Count
        exception_count = @($rows | Where-Object { $_.Status -eq 'exception' }).Count
        over_count = @($rows | Where-Object { $_.Status -eq 'over' }).Count
        dependency_violations = @($dependencyViolations)
        rows = @($rows)
    }
    $payload | ConvertTo-Json -Depth 6
    if ($Strict -and $hasErrors) { exit 1 }
    exit 0
}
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
foreach ($violation in $dependencyViolations) { Write-Warning $violation }
if ($Strict -and $hasErrors) { exit 1 }
exit 0
