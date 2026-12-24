@echo off
rem Can MinGW-w64 (winget install BrechtSanders.WinLibs.POSIX.UCRT)
rem va Rust (rustup, host x86_64-pc-windows-gnu, profile minimal)
rem   build.bat        tao bin\UniKeyGame.exe va bin\UniKeyTSF.dll
rem   build.bat test   build roi chay bo kiem thu
rem   build.bat dist   build, kiem thu, roi tao file cai dat trong dist (can git, moi thu da commit)
setlocal
cd /d "%~dp0"
set "PATH=%PATH%;%USERPROFILE%\.cargo\bin"
set OUT=build\cargo
rem Khong de lo ten nguoi dung cua may nay trong file tao ra
set "CARGO_ENCODED_RUSTFLAGS=--remap-path-prefix=%USERPROFILE%=~"
if "%1"=="dist" (
  git diff --quiet HEAD || (echo Con thay doi chua commit: ma nguon di kem se khong khop & exit /b 1)
)
cargo build --release --target-dir %OUT% -p uktsf -p unikey || exit /b 1
if not "%1"=="" (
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
if not "%1"=="dist" exit /b 0

if not exist dist mkdir dist
git archive --format=zip --prefix=UniKeyTelex/ -o build\MaNguon.zip HEAD || exit /b 1
set "UNIKEY_FILES=%OUT%\release"
set "UNIKEY_SOURCES=build\MaNguon.zip"
cargo build --release --target-dir %OUT% -p uksetup || exit /b 1
copy /y %OUT%\release\UniKeyTelex-Setup.exe dist\ >nul || exit /b 1
echo Da tao dist\UniKeyTelex-Setup.exe
