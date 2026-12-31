# SPDX-License-Identifier: GPL-3.0-or-later
# Adds the plan usage section to the Herdr desktop app's sidebar (Windows).
# Copies the mod, then adds one line to a copy of the layout you use. Your own layout is
# not changed. Run it again to update the mod.
$ErrorActionPreference = "Stop"

$mod = "claude-space-usage"
$line = '{ "id": "plan-usage", "type": "block", "size": { "px": 116 }, "min": 60, "content": { "mod": "claude-space-usage" } },'
$appHome = if ($env:HERDR_APP_HOME) { $env:HERDR_APP_HOME }
    elseif ($env:XDG_CONFIG_HOME) { Join-Path $env:XDG_CONFIG_HOME "herdr-app" }
    else { Join-Path $HOME ".config/herdr-app" }

function Fail($why) { [Console]::Error.WriteLine("install: $why"); exit 1 }

$app = Get-Command herdr-app -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty Source
if (-not $app -and $env:LOCALAPPDATA) {
    $app = Join-Path $env:LOCALAPPDATA "Programs\herdr-app\herdr-app.exe"
    if (-not (Test-Path $app)) { $app = $null }
}
if (-not $app) { Fail "herdr-app was not found. Install the Herdr desktop app first." }

# herdr-app is a window program: PowerShell itself would not wait for it.
function Herdr([string[]]$list) {
    $info = New-Object Diagnostics.ProcessStartInfo $app
    $info.Arguments = ($list | ForEach-Object { '"' + $_ + '"' }) -join " "
    $info.UseShellExecute = $false
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $p = [Diagnostics.Process]::Start($info)
    $err = $p.StandardError.ReadToEndAsync()
    $out = $p.StandardOutput.ReadToEnd()
    $p.WaitForExit()
    [pscustomobject]@{ Ok = $p.ExitCode -eq 0; Out = $out; All = ($out + $err.Result).Trim() }
}

function LayoutPath($name) { Join-Path $appHome "layouts/$name.json" }
function HasMod($name) { [IO.File]::ReadAllText((LayoutPath $name)).Contains("`"$mod`"") }

# The layout with the line added before the block that holds "id": "sidebar-footer", or null.
function AddLine($name) {
    $text = [IO.File]::ReadAllText((LayoutPath $name))
    $at = [regex]::Matches($text, '"id"\s*:\s*"sidebar-footer"')
    if ($at.Count -ne 1) { return $null }
    $depth = 0
    for ($i = $at[0].Index - 1; $i -ge 0; $i--) {
        if ($text[$i] -eq '}') { $depth++ }
        elseif ($text[$i] -eq '{') { if ($depth -eq 0) { break }; $depth-- }
    }
    if ($i -lt 0) { return $null }
    $indent = [regex]::Match($text.Substring(0, $i), '[ \t]*\z').Value
    $text.Insert($i, "$line`n$indent")
}

# 1. The mod.
$mods = Join-Path $appHome "mods"
$target = Join-Path $mods $mod
New-Item -ItemType Directory -Force $mods | Out-Null
if (Test-Path $target) { Remove-Item -Recurse -Force $target }
Copy-Item -Recurse (Join-Path $PSScriptRoot "mods/$mod") $target
$r = Herdr @("check", $target)
if (-not $r.Ok) { Fail "Herdr could not load the mod:`n$($r.All)" }
Write-Output "Copied the mod to $target"

# 2. The layout Herdr shows now.
$r = Herdr @("status")
if (-not $r.Ok) { Fail "the mod is copied. Open Herdr, then run this again to add it to the sidebar." }
$name = ($r.Out | ConvertFrom-Json).layout
if (-not $name -or -not (Test-Path (LayoutPath $name))) { Fail "could not tell which layout Herdr is showing." }
if (HasMod $name) {
    Write-Output "Your layout `"$name`" already shows it. Done."
    exit 0
}
if (-not (AddLine $name)) {
    Fail "your layout `"$name`" has no single `"sidebar-footer`" block, so nothing was changed in it.`nDuplicate the layout in Herdr and add this line where you want the section:`n  $line"
}

# 3. A copy of it with the section.
$copy = "$name-usage"
$n = 2
while (Test-Path (LayoutPath $copy)) {
    if (HasMod $copy) {
        $r = Herdr @("do", "layout.switch", "--name", $copy)
        if (-not $r.Ok) { Fail "Herdr said: $($r.All)" }
        Write-Output "Switched to your layout `"$copy`", which shows it. Done."
        exit 0
    }
    $copy = "$name-usage-$n"
    $n++
}
$r = Herdr @("do", "layout.clone", "--name", $name, "--as", $copy)
if (-not $r.Ok) { Fail "Herdr said: $($r.All)" }
$new = AddLine $copy
if (-not $new) { Fail "could not add the section to `"$copy`"." }
[IO.File]::WriteAllText((LayoutPath $copy), $new) # UTF-8 without a BOM

Start-Sleep -Seconds 2 # Herdr reads the file and notes any problem
$problem = Join-Path $appHome "layout.error"
if ((Test-Path $problem) -and [IO.File]::ReadAllText($problem).Contains("layouts/$copy.json")) {
    Fail "$([IO.File]::ReadAllText($problem))Switch back to `"$name`" with Ctrl+Shift+L."
}
Write-Output "Herdr now shows `"$copy`": your layout `"$name`" with the section above the sidebar's footer."
Write-Output "Ctrl+Shift+L switches between layouts."
