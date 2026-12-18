# Starts a browser for the `<name>.browser.mjs` part of a clip (what an export wrote, seen
# in a browser): Chrome or Edge with its own profile under <Work>\browser and the DevTools
# protocol on <Port>, on about:blank, never throttled when another window covers it, and
# letting a page read files beside it (the phone frame preloads the zine it shows).
# Nothing of yours is opened or changed.
#
# usage: tools\record\browser.ps1 [-Work <dir>] [-Port 9257]
param(
    [string]$Work = (Join-Path $env:TEMP 'c1studio-record'),
    [int]$Port = 9257
)
$ErrorActionPreference = 'Stop'
try {
    Invoke-RestMethod "http://127.0.0.1:$Port/json/version" -TimeoutSec 1 | Out-Null
    Write-Host "a browser already listens on $Port"
    return
} catch {}
$exe = @(
    "$env:ProgramFiles\Google\Chrome\Application\chrome.exe",
    "${env:ProgramFiles(x86)}\Google\Chrome\Application\chrome.exe",
    "$env:LOCALAPPDATA\Google\Chrome\Application\chrome.exe",
    "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe",
    "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $exe) { throw 'no Chrome or Edge found' }
$profile = Join-Path $Work 'browser'
New-Item -ItemType Directory -Force $profile | Out-Null
Start-Process $exe -ArgumentList "--remote-debugging-port=$Port", "--user-data-dir=`"$profile`"", '--no-first-run', '--no-default-browser-check', '--disable-background-timer-throttling', '--disable-renderer-backgrounding', '--disable-backgrounding-occluded-windows', '--allow-file-access-from-files', '--window-size=1460,1000', '--new-window', 'about:blank' | Out-Null
foreach ($i in 1..40) {
    try {
        Invoke-RestMethod "http://127.0.0.1:$Port/json/version" -TimeoutSec 1 | Out-Null
        Write-Host "browser on $Port"
        return
    } catch { Start-Sleep -Milliseconds 500 }
}
throw "the browser did not open its DevTools port $Port"
