<#
.SYNOPSIS
  Packs a Microsoft Store build of Ella into an .msix for the Store.

.DESCRIPTION
  Run after `npm run desktop:build:store`, with the engines staged
  (scripts/fetch-windows-engines.ps1). The package holds what the NSIS
  installer puts in the install folder, one folder down:

    Ella\Ella.exe               the Store build (src-tauri/target/release/ella-tauri.exe)
    Ella\*.dll                  transcribe-cpp's libraries (src-tauri/transcribe-libs)
    Ella\engines\               llama-server, Piper and the Piper voice
    Assets\                     the Store's logos (src-tauri/icons)
    AppxManifest.xml            src-tauri/windows/msix/AppxManifest.xml, filled in

  Not at the package's root: Windows looks for a packaged program's DLLs in
  the package's root before the program's own folder, and transcribe-cpp's
  ggml DLLs there would be loaded into llama-server in place of its own
  (same names, another build): it stops at once with 0xc0000139.

  The models are not packed: Ella downloads them on first launch, into app
  data, as any other install does.

  The package is unsigned. The Store signs what it publishes; to install one
  on a laptop for testing, sign it with a test certificate whose subject is
  -Publisher.

  It refuses an exe that still carries the GitHub update feed: that is the
  ordinary build, whose updater would fight the Store's.

.EXAMPLE
  npm run desktop:build:store
  ./scripts/pack-msix.ps1 -Name "NavGurukul.Ella" -Publisher "CN=..." -PublisherDisplayName "NavGurukul"
#>
param(
  # Partner Center > Product identity: Package/Identity/Name.
  [string]$Name = "NavGurukul.Ella.Placeholder",
  # Partner Center > Product identity: Package/Identity/Publisher.
  [string]$Publisher = "CN=NavGurukul Placeholder",
  # Partner Center > Product identity: Package/Properties/PublisherDisplayName.
  [string]$PublisherDisplayName = "NavGurukul",
  [string]$Engines = "",
  [string]$Exe = "",
  [string]$Out = ""
)

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$tauri = Join-Path $root "src-tauri"
if (-not $Engines) { $Engines = Join-Path $tauri "resources\engines" }
if (-not $Exe) { $Exe = Join-Path $tauri "target\release\ella-tauri.exe" }

# The Store wants four parts, the last one 0, and a first part that is not 0:
# the package's major is the app's plus one, so 0.1.32 is packed as 1.1.32.0.
$config = Get-Content (Join-Path $tauri "tauri.conf.json") -Raw | ConvertFrom-Json
if ($config.version -notmatch '^(\d+)\.(\d+)\.(\d+)$') { throw "tauri.conf.json's version '$($config.version)' is not x.y.z" }
$version = "$([int]$Matches[1] + 1).$($Matches[2]).$($Matches[3]).0"
if (-not $Out) { $Out = Join-Path $tauri "target\msix\Ella_$($config.version)_x64.msix" }

if (-not (Test-Path $Exe)) { throw "No build at ${Exe}: run npm run desktop:build:store first" }
$bytes = [IO.File]::ReadAllBytes($Exe)
$text = [Text.Encoding]::GetEncoding(28591).GetString($bytes)
if ($text.Contains("releases/latest/download/latest.json")) {
  throw "$Exe is the GitHub build (it has the update feed): run npm run desktop:build:store"
}

$bin = Join-Path $Engines "bin"
if (-not (Test-Path (Join-Path $bin "llama\llama-server.exe")) -or -not (Test-Path (Join-Path $bin "piper\piper.exe"))) {
  throw "No engines in ${Engines}: run scripts/fetch-windows-engines.ps1 first"
}

$layout = Join-Path $tauri "target\msix\layout"
if (Test-Path $layout) { Remove-Item -Recurse -Force $layout }
$app = Join-Path $layout "Ella"
New-Item -ItemType Directory -Force (Join-Path $layout "Assets") | Out-Null
New-Item -ItemType Directory -Force $app | Out-Null

Copy-Item $Exe (Join-Path $app "Ella.exe")
Get-ChildItem (Join-Path $tauri "transcribe-libs") -File |
  Where-Object { $_.Name -ne ".gitkeep" } |
  Copy-Item -Destination $app
Copy-Item $Engines (Join-Path $app "engines") -Recurse
Get-ChildItem (Join-Path $app "engines") -Recurse -Filter ".gitkeep" | Remove-Item -Force
# Nothing a program could load may sit at the root (see above).
if (Get-ChildItem $layout -File -Filter "*.dll") { throw "A DLL is at the package's root" }

foreach ($logo in "StoreLogo", "Square150x150Logo", "Square44x44Logo", "Square71x71Logo") {
  Copy-Item (Join-Path $tauri "icons\$logo.png") (Join-Path $layout "Assets\$logo.png")
}

# XML-escaped, as a Publisher is a distinguished name that may hold quotes.
function Escape([string]$value) { [Security.SecurityElement]::Escape($value) }
$manifest = Get-Content (Join-Path $tauri "windows\msix\AppxManifest.xml") -Raw
$manifest = $manifest.Replace("{{NAME}}", (Escape $Name))
$manifest = $manifest.Replace("{{PUBLISHER}}", (Escape $Publisher))
$manifest = $manifest.Replace("{{PUBLISHER_DISPLAY_NAME}}", (Escape $PublisherDisplayName))
$manifest = $manifest.Replace("{{VERSION}}", $version)
if ($manifest -match '\{\{') { throw "A value in AppxManifest.xml was not filled in" }
[IO.File]::WriteAllText((Join-Path $layout "AppxManifest.xml"), $manifest, (New-Object Text.UTF8Encoding $false))

# The newest Windows SDK's makeappx, unless MAKEAPPX names one.
$makeappx = $env:MAKEAPPX
if (-not $makeappx) {
  $kits = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin"
  $makeappx = Get-ChildItem $kits -Directory -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -match '^10\.' } |
    Sort-Object { [version]$_.Name } -Descending |
    ForEach-Object { Join-Path $_.FullName "x64\makeappx.exe" } |
    Where-Object { Test-Path $_ } |
    Select-Object -First 1
}
if (-not $makeappx) { throw "makeappx.exe not found: install the Windows SDK, or set MAKEAPPX" }

# -Out Ella.msix has no folder to make: Split-Path gives "" and New-Item refuses it.
$outDir = Split-Path -Parent $Out
if ($outDir) { New-Item -ItemType Directory -Force $outDir | Out-Null }
& $makeappx pack /o /h SHA256 /d $layout /p $Out
if ($LASTEXITCODE -ne 0) { throw "makeappx failed ($LASTEXITCODE)" }
Write-Host "Packed $Out ($version, $Name)"
