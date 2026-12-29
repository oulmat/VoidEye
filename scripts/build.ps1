param([switch]$Offline)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'env.ps1')
Push-Location -LiteralPath $Root
try {
 $args=@('build','--release','--locked');if($Offline){$args+='--offline'}
 & $CargoExe @args;if($LASTEXITCODE -ne 0){throw "Cargo failed ($LASTEXITCODE)"}
 $dist=Join-Path $Root 'dist';New-Item -ItemType Directory -Force -Path $dist|Out-Null
 $src=Join-Path $Root 'target\release\voideye.exe'
 $exe=Join-Path $dist 'VoidEye.exe'
 # Never stop an active wallpaper. Stage side by side, preserving its shared profiles.
 $running=@(Get-Process -Name VoidEye -ErrorAction SilentlyContinue | Where-Object {$_.Path -eq $exe})
 if($running.Count -gt 0){$exe=Join-Path $dist 'VoidEye-next.exe';Write-Warning 'VoidEye.exe is running; close it via tray Exit before launching VoidEye-next.exe.'}
 Copy-Item -LiteralPath $src -Destination $exe -Force
 $examples=Join-Path $Root 'eye-pack-examples';$eyes=Join-Path $dist 'eyes'
 New-Item -ItemType Directory -Force -Path $eyes|Out-Null
function Read-JsonHashtable([string]$path) {
  $raw = Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
  $map = @{}
  foreach ($prop in $raw.PSObject.Properties) {
    $inner = @{}
    foreach ($sub in $prop.Value.PSObject.Properties) { $inner[$sub.Name] = [string]$sub.Value }
    $map[$prop.Name] = $inner
  }
  return $map
}
 # Receipts track only known stock copies, never user-edited manifests/shaders.
 $receiptPath=Join-Path $dist 'stock-pack-hashes.json'
 $receipt=Read-JsonHashtable (Join-Path $PSScriptRoot 'stock-pack-v1.json')
 if(Test-Path -LiteralPath $receiptPath){
   try {$previous=Read-JsonHashtable $receiptPath;foreach($id in $previous.Keys){$receipt[$id]=$previous[$id]}}catch{Write-Warning 'Invalid previous stock-pack receipt; preserving unknown copies.'}
 }
 # Only Vesper is a runtime pack. The other three sources are embedded by build.rs.
 # Do not remove stale directories from older installations: they may hold user edits.
 foreach($reserved in @('lacuna','noctiluca','rubric')){
   if(Test-Path -LiteralPath (Join-Path $eyes $reserved)){
     Write-Warning "Leaving legacy eyes/$reserved untouched. To load edits, copy it under a new ID and reload packs."
   }
 }
 $localPackIds=@('vesper')
 foreach($id in $localPackIds){
     $from=Join-Path $examples $id;$to=Join-Path $eyes $id
     $known=$receipt[$id]
     $files=@('eye.hlsl','manifest.json')
     $same=$false
     if(Test-Path -LiteralPath $to){
       $same=$null -ne $known
       foreach($file in $files){
         $path=Join-Path $to $file
         if(!(Test-Path -LiteralPath $path) -or !$same -or (Get-FileHash -LiteralPath $path).Hash -ne $known[$file]){$same=$false}
       }
       if(!$same){Write-Warning "Preserving local eye pack '$id' (unknown or user-modified)."}
     }
     if(!(Test-Path -LiteralPath $to)){New-Item -ItemType Directory -Path $to | Out-Null;$same=$true}
     if($same){
       foreach($file in $files){Copy-Item -LiteralPath (Join-Path $from $file) -Destination (Join-Path $to $file) -Force}
       $receipt[$id]=@{}
       foreach($file in $files){$receipt[$id][$file]=(Get-FileHash -LiteralPath (Join-Path $to $file)).Hash}
     }
 }
 @{vesper=$receipt['vesper']} | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $receiptPath -Encoding utf8
 Copy-Item -LiteralPath (Join-Path $Root 'assets\PORTABLE_README.txt') -Destination (Join-Path $dist 'README.txt') -Force
 Get-Item -LiteralPath $exe | Select-Object FullName,Length
} finally {Pop-Location}
