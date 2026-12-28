param(
    [Parameter(Mandatory = $true)]
    [string]$Installer,
    [string]$InstallDir = (Join-Path $env:TEMP 'mini-mart-tauri-ci')
)

$ErrorActionPreference = 'Stop'
$env:HTTP_PROXY = 'http://127.0.0.1:9'
$env:HTTPS_PROXY = 'http://127.0.0.1:9'
$env:ALL_PROXY = 'http://127.0.0.1:9'
$env:NO_PROXY = '127.0.0.1,localhost'

$appData = Join-Path $env:APPDATA 'com.minimart.pos'
$dbFile = Join-Path $appData 'mini-mart-pos.sqlite'
$backupDir = Join-Path $appData 'backups'
$isMsi = $Installer.ToLowerInvariant().EndsWith('.msi')
$runTag = -join ((48..57) | Get-Random -Count 6)

function Assert($Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
}

function Invoke-LoopbackApi([string]$Method, [int]$Port, [string]$Path, $Body = $null, [string]$Token = $null) {
    $headers = @{}
    if ($Token) { $headers.Authorization = "Bearer $Token" }
    $request = @{
        Method = $Method
        Uri = "http://127.0.0.1:$Port/api/v1$Path"
        Headers = $headers
        TimeoutSec = 15
        NoProxy = $true
        UseBasicParsing = $true
    }
    if ($null -ne $Body) {
        $request.ContentType = 'application/json'
        $request.Body = ($Body | ConvertTo-Json -Depth 12 -Compress)
    }
    try {
        $response = Invoke-WebRequest @request
        $status = [int]$response.StatusCode
        $content = $response.Content
    } catch {
        $exception = $_.Exception
        $httpResponse = $null
        if ($exception.PSObject.Properties['Response']) { $httpResponse = $exception.Response }
        elseif ($exception.PSObject.Properties['InnerException'] -and $exception.InnerException.PSObject.Properties['Response']) {
            $httpResponse = $exception.InnerException.Response
        }
        if ($null -eq $httpResponse) { throw }
        $status = [int]$httpResponse.StatusCode
        if ($httpResponse.ContentReadStream) {
            $reader = [System.IO.StreamReader]::new($httpResponse.ContentReadStream)
            $content = $reader.ReadToEnd()
        } elseif ($exception.PSObject.Properties['ErrorDetails'] -and $exception.ErrorDetails) {
            $content = $exception.ErrorDetails.Message
        } else {
            $content = ''
        }
    }
    return @{
        Status = $status
        Content = $content
        Data = if ($content) { $content | ConvertFrom-Json } else { $null }
    }
}

function Start-DesktopApp([string]$Exe, [string]$LogPrefix) {
    $outLog = "$LogPrefix.stdout.log"
    $errLog = "$LogPrefix.stderr.log"
    $proc = Start-Process -FilePath $Exe -PassThru -RedirectStandardOutput $outLog -RedirectStandardError $errLog
    $deadline = (Get-Date).AddSeconds(45)
    while ((Get-Date) -lt $deadline) {
        if ($proc.HasExited) {
            throw "App exited before binding port (code $($proc.ExitCode)); stderr: $(Get-Content $errLog -Raw)"
        }
        $listener = Get-NetTCPConnection -OwningProcess $proc.Id -State Listen -ErrorAction SilentlyContinue |
            Where-Object { $_.LocalAddress -eq '127.0.0.1' } |
            Select-Object -First 1
        if ($listener) {
            $external = Get-NetTCPConnection -OwningProcess $proc.Id -State Listen -ErrorAction SilentlyContinue |
                Where-Object { $_.LocalAddress -ne '127.0.0.1' }
            Assert ($null -eq $external) 'App bound a non-loopback address'
            return @{ Process = $proc; Port = [int]$listener.LocalPort; OutLog = $outLog; ErrLog = $errLog }
        }
        Start-Sleep -Milliseconds 300
    }
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    throw "Timed out waiting for loopback listener; stderr: $(Get-Content $errLog -Raw)"
}

function Stop-DesktopApp($Process) {
    if (-not $Process.HasExited) {
        Stop-Process -Id $Process.Id -Force
        $Process.WaitForExit(15000) | Out-Null
    }
}

function Find-InstalledExe([string]$Target) {
    foreach ($name in @('mini-mart-pos.exe', 'Mini Mart POS.exe')) {
        $candidate = Join-Path $Target $name
        if (Test-Path $candidate) { return $candidate }
    }
    $exes = Get-ChildItem -LiteralPath $Target -Filter '*.exe' -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -notlike 'uninstall*' -and $_.Name -notlike 'unins*' }
    if ($exes) { return ($exes | Select-Object -First 1).FullName }
    $files = (Get-ChildItem -LiteralPath $Target -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Name) -join ', '
    throw "Installed executable missing in $Target (files: $files)"
}

function Find-MsiExe() {
    $roots = @(
        'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'
        'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'
        'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*'
    )
    foreach ($root in $roots) {
        $entries = Get-ItemProperty -Path $root -ErrorAction SilentlyContinue |
            Where-Object { $_.DisplayName -eq 'Mini Mart POS' }
        foreach ($entry in $entries) {
            if ($entry.DisplayIcon) {
                $icon = ($entry.DisplayIcon -split ',')[0].Trim('"')
                if ($icon -and (Test-Path $icon)) { return $icon }
            }
            if ($entry.InstallLocation) {
                try { return Find-InstalledExe $entry.InstallLocation } catch { }
            }
        }
    }
    foreach ($base in @((Join-Path $env:LOCALAPPDATA 'Mini Mart POS'), (Join-Path $env:ProgramFiles 'Mini Mart POS'), (Join-Path ${env:ProgramFiles(x86)} 'Mini Mart POS'))) {
        if (Test-Path $base) {
            try { return Find-InstalledExe $base } catch { }
        }
    }
    throw 'MSI installed executable not found in registry or default install locations'
}

function Install-App([string]$Path, [string]$Target) {
    if ($isMsi) {
        $proc = Start-Process -FilePath 'msiexec.exe' -ArgumentList @('/i', "`"$Path`"", '/qn', '/norestart', "INSTALLDIR=$Target") -Wait -PassThru
        Assert ($proc.ExitCode -eq 0 -or $proc.ExitCode -eq 3010) "MSI install failed with exit code $($proc.ExitCode): $Path"
        return Find-MsiExe
    } else {
        $proc = Start-Process -FilePath $Path -ArgumentList @('/S', "/D=$Target") -Wait -PassThru
        Assert ($proc.ExitCode -eq 0) "NSIS install failed with exit code $($proc.ExitCode): $Path"
    }
    return Find-InstalledExe $Target
}

function Uninstall-App([string]$Target) {
    if ($isMsi) {
        $proc = Start-Process -FilePath 'msiexec.exe' -ArgumentList @('/x', "`"$Installer`"", '/qn', '/norestart') -Wait -PassThru
        Assert ($proc.ExitCode -eq 0 -or $proc.ExitCode -eq 3010) "MSI uninstall failed with exit code $($proc.ExitCode)"
        return
    }
    $uninstaller = Join-Path $Target 'uninstall.exe'
    Assert (Test-Path $uninstaller) 'NSIS uninstaller missing'
    $proc = Start-Process -FilePath $uninstaller -ArgumentList @('/S', "_?=$Target") -Wait -PassThru
    Assert ($proc.ExitCode -eq 0) "NSIS uninstaller failed with exit code $($proc.ExitCode)"
}

function Invoke-PosChecks([int]$Port, [string]$Phase) {
    $login = Invoke-LoopbackApi 'POST' $Port '/login' @{ email = 'admin@gmail.com'; password = 'asdffdsa' }
    Assert ($login.Status -eq 200 -and $login.Data.token) "$Phase login failed"
    $token = $login.Data.token

    $me = Invoke-LoopbackApi 'GET' $Port '/me' $null $token
    Assert ($me.Data.user.email -eq 'admin@gmail.com') "$Phase /me mismatch"
    Assert ($me.Data.user.permissions.Count -eq 8) "$Phase permissions mismatch"

    foreach ($endpoint in @('/dashboard', '/reports/summary', '/settings/receipt', '/users/permissions', '/customers?page=1', '/inventory', '/stock-movements', '/units', '/categories')) {
        $res = Invoke-LoopbackApi 'GET' $Port $endpoint $null $token
        Assert ($res.Status -eq 200) "$Phase GET $endpoint failed with $($res.Status)"
    }

    $receipt = Invoke-LoopbackApi 'GET' $Port '/settings/receipt' $null $token
    Assert ($receipt.Data.data.shop_name -eq 'Mini Mart') "$Phase receipt shop name mismatch"

    $category = Invoke-LoopbackApi 'POST' $Port '/categories' @{ name = "CI Cat $Phase $runTag" } $token
    Assert ($category.Status -eq 201 -and $category.Data.id) "$Phase category create failed: $($category.Content)"
    $brand = Invoke-LoopbackApi 'POST' $Port '/brands' @{ name = "CI Brand $Phase" } $token
    Assert ($brand.Status -eq 201 -and $brand.Data.id) "$Phase brand create failed: $($brand.Content)"
    $unitRef = "new:CI Unit $Phase"
    $customer = Invoke-LoopbackApi 'POST' $Port '/customers' @{ name = "CI Customer $Phase $runTag" } $token
    Assert ($customer.Status -eq 201 -and $customer.Data.id) "$Phase customer create failed: $($customer.Content)"
    $customerId = [int]$customer.Data.id

    $barcodeTest = "8859$runTag$($Phase.Length)"
    $barcode = Invoke-LoopbackApi 'GET' $Port "/products-barcode/$barcodeTest" $null $token
    Assert ($barcode.Status -eq 404) "$Phase barcode lookup for nonexistent product should 404"

    $boundary = '----MiniMartCIBoundary'
    $png = [Convert]::FromBase64String('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFAAH/q842iQAAAABJRU5ErkJggg==')
    $fields = @{
        name = "CI Product $Phase"
        unit_id = $unitRef
        purchase_price = '100'
        selling_price = '1000'
        stock = '10'
        min_stock = '2'
        category_id = "$($category.Data.id)"
        brand_id = "$($brand.Data.id)"
        barcode = "8859$runTag$($Phase.Length)"
    }
    $parts = [System.Collections.Generic.List[byte]]::new()
    foreach ($key in $fields.Keys) {
        $part = "--$boundary`r`nContent-Disposition: form-data; name=`"$key`"`r`n`r`n$($fields[$key])`r`n"
        $parts.AddRange([System.Text.Encoding]::UTF8.GetBytes($part))
    }
    $head = "--$boundary`r`nContent-Disposition: form-data; name=`"image`"; filename=`"ci.png`"`r`nContent-Type: image/png`r`n`r`n"
    $tail = "`r`n--$boundary--`r`n"
    $parts.AddRange([System.Text.Encoding]::UTF8.GetBytes($head))
    $parts.AddRange($png)
    $parts.AddRange([System.Text.Encoding]::UTF8.GetBytes($tail))
    $form = @{
        Method = 'POST'
        Uri = "http://127.0.0.1:$Port/api/v1/products"
        Headers = @{ Authorization = "Bearer $token" }
        ContentType = "multipart/form-data; boundary=$boundary"
        Body = $parts.ToArray()
        TimeoutSec = 15
        NoProxy = $true
        UseBasicParsing = $true
    }
    $productResponse = Invoke-WebRequest @form
    $product = $productResponse.Content | ConvertFrom-Json
    Assert ($productResponse.StatusCode -eq 201 -and $product.image_url -like '/storage/*') "$Phase product image upload failed: $($productResponse.Content)"

    $barcodeLookup = Invoke-LoopbackApi 'GET' $Port "/products-barcode/$barcodeTest" $null $token
    Assert ($barcodeLookup.Status -eq 200 -and $barcodeLookup.Data.id -eq $product.id) "$Phase barcode lookup failed"
    $unitId = [int]$barcodeLookup.Data.matched_unit.unit_id
    Assert ($unitId -gt 0) "$Phase unit creation with product failed"

    $img = Invoke-WebRequest -Uri "http://127.0.0.1:$Port$($product.image_url)" -NoProxy -UseBasicParsing -TimeoutSec 15
    Assert ($img.StatusCode -eq 200 -and $img.Headers.'Content-Type' -like 'image/*') "$Phase local media serving failed"

    $sale = Invoke-LoopbackApi 'POST' $Port '/sales' @{
        items = @(@{ product_id = $product.id; unit_id = $unitId; quantity = 2; unit_price = 1000; discount_amount = 250 })
        discount_amount = 250
        payments = @(@{ method = 'cash'; amount = 1000 }, @{ method = 'card'; amount = 750 })
    } $token
    Assert ($sale.Status -eq 201 -and $sale.Data.invoice_no -like 'INV-*') "$Phase split payment sale failed: $($sale.Content)"
    Assert ([int]$sale.Data.change_amount -eq 250) "$Phase change amount mismatch: $($sale.Content)"
    Assert ($sale.Data.payments.Count -eq 2) "$Phase split payments not applied: $($sale.Content)"

    $void = Invoke-LoopbackApi 'DELETE' $Port "/sales/$($sale.Data.id)" $null $token
    Assert ($void.Status -eq 200) "$Phase sale void failed: $($void.Content)"

    $credit = Invoke-LoopbackApi 'POST' $Port '/sales' @{
        customer_id = $customerId
        payment_method = 'credit'
        items = @(@{ product_id = $product.id; unit_id = $unitId; quantity = 1; unit_price = 1000 })
        paid_amount = 0
    } $token
    Assert ($credit.Status -eq 201 -and [int]$credit.Data.due_amount -eq 1000) "$Phase credit sale failed: $($credit.Content)"

    $repayment = Invoke-LoopbackApi 'POST' $Port "/customers/$customerId/payments" @{ amount = 250; method = 'cash' } $token
    Assert ($repayment.Status -eq 201 -or $repayment.Status -eq 200) "$Phase repayment failed: $($repayment.Content)"

    Assert (Test-Path $dbFile) "$Phase database file missing"
    Assert (Test-Path $backupDir) "$Phase backups directory missing"
}

Assert (Test-Path $Installer) "Installer not found: $Installer"
if (Test-Path $InstallDir) { Remove-Item -LiteralPath $InstallDir -Recurse -Force }
New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
$preExistingDb = Test-Path $dbFile

$firstExe = Install-App $Installer $InstallDir
$first = Start-DesktopApp $firstExe (Join-Path $env:TEMP 'mini-mart-first')
Invoke-PosChecks $first.Port 'FreshInstall'
Stop-DesktopApp $first.Process

$secondExe = Install-App $Installer $InstallDir
$second = Start-DesktopApp $secondExe (Join-Path $env:TEMP 'mini-mart-upgrade')
Invoke-PosChecks $second.Port 'Upgrade'
$login = Invoke-LoopbackApi 'POST' $second.Port '/login' @{ email = 'admin@gmail.com'; password = 'asdffdsa' }
$categories = Invoke-LoopbackApi 'GET' $second.Port '/categories?all=1' $null $login.Data.token
Assert ($categories.Content -like '*CI Cat FreshInstall*') 'Data lost after upgrade/restart'
Stop-DesktopApp $second.Process

Uninstall-App $InstallDir
Assert (Test-Path $dbFile) 'Database was deleted on uninstall'

$thirdExe = Install-App $Installer $InstallDir
$third = Start-DesktopApp $thirdExe (Join-Path $env:TEMP 'mini-mart-reinstall')
$token = (Invoke-LoopbackApi 'POST' $third.Port '/login' @{ email = 'admin@gmail.com'; password = 'asdffdsa' }).Data.token
$categories = Invoke-LoopbackApi 'GET' $third.Port '/categories?all=1' $null $token
Assert ($categories.Content -like '*CI Cat Upgrade*') 'Data lost after uninstall/reinstall'
Stop-DesktopApp $third.Process

Write-Output "PASS: Windows Tauri installer regression (preExistingDb=$preExistingDb, appData=$appData, db=$dbFile)"
