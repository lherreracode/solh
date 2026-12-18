@echo off
setlocal
set "LANZADOR=%~dp0launcher\target\release\solh.exe"
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
if exist "%LANZADOR%" goto arrancar
where cargo.exe >nul 2>nul
if not errorlevel 1 goto compilar
where winget.exe >nul 2>nul
if errorlevel 1 goto sin_rust
echo Instalando Rust con winget...
winget install --id Rustlang.Rustup --exact --source winget --accept-source-agreements --accept-package-agreements
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
where cargo.exe >nul 2>nul
if errorlevel 1 (
  echo Rust se instalo, pero no se encontro cargo. Volve a abrir la terminal y ejecuta solh.cmd otra vez.
  exit /b 1
)

:compilar
cargo build --release --quiet --manifest-path "%~dp0launcher\Cargo.toml"
if errorlevel 1 exit /b 1

:arrancar
"%LANZADOR%" --preparar-windows %*
exit /b %errorlevel%

:sin_rust
echo No se encontro Rust ni winget. Instala Rust desde https://rustup.rs o App Installer de Microsoft y volve a ejecutar solh.cmd.
exit /b 1
