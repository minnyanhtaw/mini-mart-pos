$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$phpExe = Join-Path $root 'php\php.exe'
$backend = Join-Path $root 'backend'
$dbFile = $env:DB_DATABASE

if (-not (Test-Path $phpExe)) {
    throw "Bundled PHP not found at $phpExe"
}
if (-not (Test-Path $backend)) {
    throw "Bundled backend not found at $backend"
}
if (-not $dbFile) {
    throw 'DB_DATABASE is not set'
}

$dbDir = Split-Path -Parent $dbFile
New-Item -ItemType Directory -Force -Path $dbDir | Out-Null
if (-not (Test-Path $dbFile)) {
    New-Item -ItemType File -Path $dbFile | Out-Null
}

Push-Location $backend
try {
    & $phpExe artisan migrate --force
    if ($LASTEXITCODE -ne 0) {
        throw 'Database migration failed.'
    }
    & $phpExe artisan db:seed --force
    if ($LASTEXITCODE -ne 0) {
        throw 'Database seeding failed.'
    }
} finally {
    Pop-Location
}

Write-Host 'Mini Mart POS desktop database is ready.'
