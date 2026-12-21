# Records the feature clips for docs/features/*.md and docs/projects/, and the README's tour (docs/media/demo.gif).
#
# usage: tools\record\record.ps1 [-Only search,map] [-Mp4] [-FromFrames] [-Exe <c1studio.exe>] [-Work <dir>] [-Port 9223] [-BrowserPort 9257]
#
# Runs each scenario in scenarios\ against the recording instance (start.ps1 starts it if
# it isn't running), keeps the frames in <Work>\frames\<name>\, and writes
# docs\media\features\<name>.gif (and <name>.mp4 with -Mp4, which needs ffmpeg).
# Frames from an earlier run can be encoded again without recording: -FromFrames.
# A scenario with a `<name>.browser.mjs` beside it goes on in a browser (browser.ps1),
# its frames joined after the app's. The films ($films) are MP4 only, with or without -Mp4.
param(
    [string[]]$Only,
    [string]$Exe = (Join-Path $PSScriptRoot '..\..\target\release\c1studio.exe'),
    [switch]$Mp4,
    [switch]$FromFrames,
    [string]$Work = (Join-Path $env:TEMP 'c1studio-record'),
    [int]$Port = 9223,
    [int]$BrowserPort = 9257,
    [int]$Width = 960,
    [int]$Fps = 10
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$media = Join-Path $here '..\..\docs\media\features'
$order = 'search', 'filters', 'browse', 'sort', 'match', 'edit', 'hidden', 'trash', 'keywords', 'albums', 'analysis', 'alike', 'map', 'places', 'refine', 'trips', 'history', 'changes', 'projects', 'versions', 'compare-versions', 'book', 'book-story', 'layouts', 'book-text', 'export-album', 'walls', 'exhibition', 'export-book', 'zine', 'pick-changes', 'grades', 'ai', 'folders', 'demo'
$names = if ($Only) { $Only } else { $order }
$films = 'exhibition'
$env:C1_RECORD_WORK = $Work

if (-not $FromFrames) { & (Join-Path $here 'start.ps1') -Exe $Exe -Work $Work -Port $Port }

foreach ($name in $names) {
    $scenario = Join-Path $here "scenarios\$name.mjs"
    if (-not (Test-Path $scenario)) { throw "no scenario $scenario" }
    $frames = Join-Path $Work "frames\$name"
    $browser = Join-Path $here "scenarios\$name.browser.mjs"
    if (-not $FromFrames) {
        Write-Host "== $name"
        node (Join-Path $here 'drive.mjs') $scenario $frames --port $Port
        if ($LASTEXITCODE) { throw "$name failed" }
        if (Test-Path $browser) {
            & (Join-Path $here 'browser.ps1') -Work $Work -Port $BrowserPort
            node (Join-Path $here 'drive.mjs') $browser "$frames-browser" --port $BrowserPort
            if ($LASTEXITCODE) { throw "$name (browser) failed" }
        }
    }
    if (Test-Path $browser) {
        python (Join-Path $here 'join.py') $frames "$frames-browser" "$frames-joined"
        if ($LASTEXITCODE) { throw "joining $name failed" }
        $frames = "$frames-joined"
    }
    if ($films -contains $name) {
        python (Join-Path $here 'to_mp4.py') $frames (Join-Path $media "$name.mp4")
        if ($LASTEXITCODE) { throw "encoding $name failed" }
        continue
    }
    # The README's tour goes beside the README's stills, at a low rate to keep it small.
    $gif = if ($name -eq 'demo') { Join-Path $media '..\demo.gif' } else { Join-Path $media "$name.gif" }
    $rate = if ($name -eq 'demo') { 3 } else { $Fps }
    python (Join-Path $here 'assemble.py') $frames $gif --width $Width --fps $rate
    if ($LASTEXITCODE) { throw "assembling $name failed" }
    if ($Mp4) {
        python (Join-Path $here 'to_mp4.py') $frames (Join-Path $media "$name.mp4")
        if ($LASTEXITCODE) { throw "encoding $name failed" }
    }
}
