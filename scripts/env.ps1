# Dot-source this file: . .\scripts\env.ps1
$ErrorActionPreference='Stop'
$Root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$Cargo=Get-Command cargo.exe -ErrorAction SilentlyContinue
if($Cargo){$CargoExe=$Cargo.Source}else{$CargoExe=Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'}
if(!(Test-Path -LiteralPath $CargoExe)){throw 'Rust x86_64-pc-windows-gnu required.'}
$RustBin=Split-Path -Parent $CargoExe
$Sysroot=& (Join-Path $RustBin 'rustc.exe') --print sysroot
$GccSource=Join-Path $Sysroot 'lib\rustlib\x86_64-pc-windows-gnu\lib\self-contained'
$LlvmBin=Join-Path $Root '.tools\llvm-mingw-20261215-msvcrt-x86_64\bin'
if(!(Test-Path -LiteralPath (Join-Path $LlvmBin 'x86_64-w64-mingw32-clang.exe'))){throw 'Portable LLVM-MinGW msvcrt x64 required under .tools; see README.'}
$Runtime=Join-Path $Root '.tools\gcc-runtime'
New-Item -ItemType Directory -Force -Path $Runtime | Out-Null
foreach($n in 'libgcc.a','libgcc_eh.a'){
 $from=Join-Path $GccSource $n; $to=Join-Path $Runtime $n
 if(!(Test-Path -LiteralPath $to) -or ((Get-FileHash -LiteralPath $from).Hash -ne (Get-FileHash -LiteralPath $to).Hash)){Copy-Item -LiteralPath $from -Destination $to -Force}
}
$env:CARGO_HOME=Join-Path $Root '.tools\cargo-home'
$env:PATH="$LlvmBin;$RustBin;$env:PATH"
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=Join-Path $LlvmBin 'x86_64-w64-mingw32-clang.exe'
$env:RUSTFLAGS="-Lnative=$Runtime"
$env:VOID_EYE_WINDRES=Join-Path $LlvmBin 'x86_64-w64-mingw32-windres.exe'
# Only LLVM crt/linker plus two GCC archives; mixing the entire CRT from the Rust sysroot caused startup access violations.
