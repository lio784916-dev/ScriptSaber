[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [string]$Prompt,
    [string]$File,
    [switch]$ReadOnly,
    [string]$Session,
    [string]$Model = "",
    [string]$Variant = "",
    [int]$Timeout = 600,
    [string]$Opencode = "opencode"
)

$ErrorActionPreference = "Stop"
$utf8NoBom = [System.Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding = $utf8NoBom
$OutputEncoding = $utf8NoBom

if ($env:SCRIPTSABER_AI_ACTIVE -eq "1") {
    [Console]::Error.WriteLine("error: recursive ai.ps1 call is forbidden. You are already running as the worker subagent; perform the task directly.")
    exit 2
}

function Quote-WinArg([string]$Value) {
    if ($null -eq $Value -or $Value.Length -eq 0) { return '""' }
    if ($Value -notmatch '[\s"]') { return $Value }
    $sb = [System.Text.StringBuilder]::new('"')
    $slashes = 0
    foreach ($ch in $Value.ToCharArray()) {
        if ($ch -eq '\') {
            $slashes++
        } elseif ($ch -eq '"') {
            [void]$sb.Append('\', $slashes * 2 + 1)
            [void]$sb.Append('"')
            $slashes = 0
        } else {
            if ($slashes -gt 0) { [void]$sb.Append('\', $slashes); $slashes = 0 }
            [void]$sb.Append($ch)
        }
    }
    if ($slashes -gt 0) { [void]$sb.Append('\', $slashes * 2) }
    [void]$sb.Append('"')
    return $sb.ToString()
}

if ([string]::IsNullOrEmpty($Prompt) -and [string]::IsNullOrEmpty($File)) {
    [Console]::Error.WriteLine("Usage: .\tools\ai.ps1 [-ReadOnly] [-Session <id>] [-Model <provider/model[#variant]>] [-Variant <name>] [-Timeout <sec>] (<prompt> | -File <path>)")
    exit 2
}
if (-not [string]::IsNullOrEmpty($Prompt) -and -not [string]::IsNullOrEmpty($File)) {
    [Console]::Error.WriteLine("error: specify either <prompt> or -File, not both.")
    exit 2
}
if ($Timeout -le 0) {
    [Console]::Error.WriteLine("error: -Timeout must be positive.")
    exit 2
}

$message = if (-not [string]::IsNullOrEmpty($File)) {
    if (-not (Test-Path -LiteralPath $File)) {
        [Console]::Error.WriteLine("error: file not found: $File")
        exit 2
    }
    [System.IO.File]::ReadAllText((Resolve-Path -LiteralPath $File).Path, $utf8NoBom)
} else {
    $Prompt
}

if ($message.Length -gt 30000) {
    [Console]::Error.WriteLine("error: prompt exceeds 30,000 characters (Windows command-line limit).")
    exit 2
}

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$configPath = Join-Path $PSScriptRoot "ai-opencode.jsonc"
$agent = if ($ReadOnly) { "ai-read" } else { "ai-worker" }

$cmd = Get-Command $Opencode -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $cmd) {
    $cmd = Get-Command $Opencode -ErrorAction SilentlyContinue | Select-Object -First 1
}
if (-not $cmd) {
    $freshPath = @([Environment]::GetEnvironmentVariable("Path", "Machine"), [Environment]::GetEnvironmentVariable("Path", "User")) -join ";"
    if ($freshPath) {
        $env:PATH = "$env:PATH;$freshPath"
        $cmd = Get-Command $Opencode -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        if (-not $cmd) {
            $cmd = Get-Command $Opencode -ErrorAction SilentlyContinue | Select-Object -First 1
        }
    }
}
if (-not $cmd) {
    [Console]::Error.WriteLine("error: opencode executable not found: $Opencode")
    exit 2
}

$argList = [System.Collections.Generic.List[string]]::new()
$execFile = $cmd.Source
if ($execFile -match '\.ps1$') {
    $execFile = "powershell.exe"
    foreach ($a in @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", $cmd.Source)) {
        $argList.Add($a)
    }
}
$defaultModel = if ($ReadOnly) { "openrouter/deepseek/deepseek-v4.1-flash-1017" } else { "openrouter/openai/gpt-6.1-terra" }
$defaultVariant = if ($ReadOnly) { "high" } else { "low" }
$resolvedModel = if ([string]::IsNullOrEmpty($Model)) { $defaultModel } else { $Model }
$resolvedVariant = if ($PSBoundParameters.ContainsKey("Variant")) { $Variant } else { $defaultVariant }
$modelSpec = if ($resolvedModel.Contains("#") -or [string]::IsNullOrEmpty($resolvedVariant)) {
    $resolvedModel
} else {
    "$resolvedModel#$resolvedVariant"
}
foreach ($a in @("run", "--standalone", "--format", "json", "--agent", $agent, "--model", $modelSpec)) {
    $argList.Add($a)
}
if (-not [string]::IsNullOrEmpty($Session)) {
    $argList.Add("--session")
    $argList.Add($Session)
}
$argList.Add($message)

$psi = [System.Diagnostics.ProcessStartInfo]::new()
$psi.FileName = $execFile
$psi.Arguments = ($argList | ForEach-Object { Quote-WinArg $_ }) -join " "
$psi.WorkingDirectory = $repoRoot
$psi.UseShellExecute = $false
$psi.RedirectStandardInput = $true
$psi.RedirectStandardOutput = $true
$psi.RedirectStandardError = $true
$psi.StandardOutputEncoding = $utf8NoBom
$psi.StandardErrorEncoding = $utf8NoBom
$psi.EnvironmentVariables["OPENCODE_CONFIG"] = $configPath
$psi.EnvironmentVariables["SCRIPTSABER_AI_ACTIVE"] = "1"

$proc = [System.Diagnostics.Process]::new()
$proc.StartInfo = $psi
try {
    [void]$proc.Start()
    $proc.StandardInput.Close()
} catch {
    [Console]::Error.WriteLine("error: failed to start opencode: $($_.Exception.Message)")
    exit 2
}

$stdoutTask = $proc.StandardOutput.ReadToEndAsync()
$stderrTask = $proc.StandardError.ReadToEndAsync()
$timedOut = -not $proc.WaitForExit($Timeout * 1000)

if ($timedOut) {
    & taskkill /T /F /PID $proc.Id 2>$null | Out-Null
    [void]$proc.WaitForExit(5000)
}

$stdoutText = $stdoutTask.GetAwaiter().GetResult()
$stderrText = $stderrTask.GetAwaiter().GetResult()
$exitCode = if ($timedOut) { -1 } else { $proc.ExitCode }

$logDir = Join-Path $repoRoot "target\ai"
[void](New-Item -ItemType Directory -Force -Path $logDir)
$logPath = Join-Path $logDir "last.jsonl"
$stderrPath = Join-Path $logDir "last.stderr.log"
[System.IO.File]::WriteAllText($logPath, $stdoutText, $utf8NoBom)
[System.IO.File]::WriteAllText($stderrPath, $stderrText, $utf8NoBom)

$sessionId = ""
$cost = 0.0
$stopMessageId = $null
$texts = [System.Collections.Generic.List[object]]::new()

foreach ($line in ($stdoutText -split "`r?`n")) {
    $trimmed = $line.Trim()
    if ($trimmed.Length -eq 0) { continue }
    try {
        $ev = $trimmed | ConvertFrom-Json
    } catch {
        continue
    }
    if ($ev.PSObject.Properties["sessionID"] -and $ev.sessionID) {
        $sessionId = [string]$ev.sessionID
    } elseif ($ev.PSObject.Properties["part"] -and $ev.part -and $ev.part.PSObject.Properties["sessionID"] -and $ev.part.sessionID) {
        $sessionId = [string]$ev.part.sessionID
    }
    if (-not ($ev.PSObject.Properties["part"] -and $ev.part)) { continue }
    $part = $ev.part
    switch ($ev.type) {
        "text" {
            $mid = if ($part.PSObject.Properties["messageID"]) { [string]$part.messageID } else { "" }
            $txt = if ($part.PSObject.Properties["text"]) { [string]$part.text } else { "" }
            $texts.Add([PSCustomObject]@{ MessageId = $mid; Text = $txt })
        }
        "step_finish" {
            if ($part.PSObject.Properties["cost"] -and $null -ne $part.cost) {
                $cost += [double]$part.cost
            }
            if ($part.PSObject.Properties["reason"] -and $part.reason -eq "stop" -and $part.PSObject.Properties["messageID"]) {
                $stopMessageId = [string]$part.messageID
            }
        }
    }
}

$reply = ""
if ($null -ne $stopMessageId) {
    $reply = (($texts | Where-Object { $_.MessageId -eq $stopMessageId } | ForEach-Object { $_.Text }) -join "")
} elseif ($texts.Count -gt 0) {
    $lastMid = $texts[$texts.Count - 1].MessageId
    $reply = (($texts | Where-Object { $_.MessageId -eq $lastMid } | ForEach-Object { $_.Text }) -join "")
}

if ($reply.Length -gt 0) {
    [Console]::Out.Write($reply)
    if (-not $reply.EndsWith("`n")) { [Console]::Out.WriteLine() }
}

if ($timedOut) {
    [Console]::Error.WriteLine("error: timed out after $Timeout seconds.")
}
if (-not [string]::IsNullOrWhiteSpace($stderrText) -and ($timedOut -or $exitCode -ne 0 -or $reply.Length -eq 0)) {
    [Console]::Error.WriteLine($stderrText.TrimEnd())
}

$costText = $cost.ToString("0.0000", [System.Globalization.CultureInfo]::InvariantCulture)
$sessionLabel = if ($sessionId) { $sessionId } else { "-" }
[Console]::Out.WriteLine("---")
[Console]::Out.WriteLine("[ai] mode=$agent model=$modelSpec session=$sessionLabel cost=`$$costText log=target/ai/last.jsonl")
if ($ReadOnly) {
    [Console]::Out.WriteLine("[必須確認] これは下位モデルの出力です。根拠となるファイルや事実関係を必ず上位モデル自身で確認してください。")
} else {
    [Console]::Out.WriteLine("[必須確認] これは下位モデルの出力です。変更内容（git diff / git status）とテスト結果を必ず上位モデル自身で確認・受け入れしてください。")
}

if ($timedOut) { exit 1 }
if ($exitCode -ne 0) { exit $exitCode }
if ($null -eq $stopMessageId) { exit 1 }
exit 0
