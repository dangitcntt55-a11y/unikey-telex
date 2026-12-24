@echo off
rem Can MinGW-w64 (winget install BrechtSanders.WinLibs.POSIX.UCRT)
rem va Rust (rustup, host x86_64-pc-windows-gnu, profile minimal)
rem   build.bat        tao bin\UniKeyGame.exe va bin\UniKeyTSF.dll
rem   build.bat test   build roi chay bo kiem thu
setlocal
cd /d "%~dp0"
set "PATH=%PATH%;%USERPROFILE%\.cargo\bin"
set OUT=build\cargo
rem Khong de lo ten nguoi dung cua may nay trong file tao ra
set "CARGO_ENCODED_RUSTFLAGS=--remap-path-prefix=%USERPROFILE%=~"
cargo build --release --target-dir %OUT% -p uktsf -p unikey || exit /b 1
if "%1"=="test" (
  cargo test --release --target-dir %OUT% || exit /b 1
)
if not exist bin mkdir bin
rem Ban dang chay khong ghi de duoc nhung doi ten duoc
del /q bin\*.cu >nul 2>&1
for %%f in (UniKeyGame.exe UniKeyTSF.dll) do (
  fc /b %OUT%\release\%%f bin\%%f >nul 2>&1 || (
    if exist bin\%%f move bin\%%f bin\%%f.%RANDOM%.cu >nul
    copy /y %OUT%\release\%%f bin\%%f >nul || exit /b 1
  )
)
del /q bin\*.cu >nul 2>&1
echo Da tao bin\UniKeyGame.exe va bin\UniKeyTSF.dll
