$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$phpDir = Join-Path $root 'php'
$phpExe = Join-Path $phpDir 'php.exe'
$phpIni = Join-Path $phpDir 'php.ini'
$extDir = Join-Path $phpDir 'ext'
$backend = Join-Path $root 'backend'
$dbFile = $env:DB_DATABASE

if (-not (Test-Path $phpExe)) { throw "Bundled PHP not found at $phpExe" }
if (-not (Test-Path $phpIni)) { throw "Bundled php.ini not found at $phpIni" }
if (-not (Test-Path $extDir)) { throw "Bundled PHP ext directory not found at $extDir" }
if (-not (Test-Path $backend)) { throw "Bundled backend not found at $backend" }
if (-not $dbFile) { throw 'DB_DATABASE is not set' }

function Invoke-BundledPhp {
    param([string[]]$Arguments)
    $prev = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $output = & $phpExe -n -c $phpIni -d "extension_dir=$extDir" @Arguments 2>&1
    $code = $LASTEXITCODE
    $ErrorActionPreference = $prev
    $text = (($output | ForEach-Object { $_.ToString() }) -join [Environment]::NewLine).Trim()
    return @{ Code = $code; Output = $text }
}

$version = Invoke-BundledPhp -Arguments @('-v')
if ($version.Code -ne 0) { throw "Bundled PHP failed to start:`n$($version.Output)" }

$modules = Invoke-BundledPhp -Arguments @('-m')
if ($modules.Code -ne 0) { throw "Failed to inspect bundled PHP modules:`n$($modules.Output)" }
if ($modules.Output -match 'Warning|Unable to load dynamic library') {
    throw "Bundled PHP has extension loading errors:`n$($modules.Output)"
}
foreach ($module in @('openssl','pdo_sqlite','sqlite3','mbstring','curl','fileinfo','gd','zip','intl','bcmath','exif')) {
    if ($modules.Output -notmatch "(?im)^$module$") {
        throw "Required PHP module missing: $module`n$($modules.Output)"
    }
}

$sqlite = Invoke-BundledPhp -Arguments @('-r', "new PDO('sqlite::memory:'); echo 'SQLITE_OK';")
if ($sqlite.Code -ne 0 -or $sqlite.Output -notmatch 'SQLITE_OK') {
    throw "Bundled PHP cannot open SQLite via PDO:`n$($sqlite.Output)"
}

$dbDir = Split-Path -Parent $dbFile
New-Item -ItemType Directory -Force -Path $dbDir | Out-Null
if (-not (Test-Path $dbFile)) {
    New-Item -ItemType File -Path $dbFile | Out-Null
}

Push-Location $backend
try {
    $migrate = Invoke-BundledPhp -Arguments @('artisan', 'migrate', '--force', '--no-interaction')
    if ($migrate.Code -ne 0) {
        throw "Database migration failed.`n$($migrate.Output)"
    }
    Write-Host $migrate.Output

    $seed = Invoke-BundledPhp -Arguments @('artisan', 'db:seed', '--force', '--no-interaction')
    if ($seed.Code -ne 0) {
        throw "Database seeding failed.`n$($seed.Output)"
    }
    Write-Host $seed.Output
} finally {
    Pop-Location
}

Write-Host 'Mini Mart POS desktop database is ready.'
