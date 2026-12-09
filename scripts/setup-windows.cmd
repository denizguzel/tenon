@echo off
rem Sets up the Windows side of a Tenon development machine. Run it in cmd (not as
rem administrator; winget asks for elevation where an installer needs it). Safe to run again:
rem winget skips what is already installed.
rem
rem Then, inside WSL: scripts/setup-wsl.sh

echo == Git for Windows (Windows tests run the git CLI)
winget install --id Git.Git -e --source winget --accept-package-agreements --accept-source-agreements
echo == GitHub CLI
winget install --id GitHub.cli -e --source winget --accept-package-agreements --accept-source-agreements
echo == Visual Studio Build Tools with the C++ workload (MSVC linker and Windows SDK)
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --source winget --accept-package-agreements --accept-source-agreements --override "--quiet --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
echo == Rust (rustup, MSVC toolchain)
winget install --id Rustlang.Rustup -e --source winget --accept-package-agreements --accept-source-agreements

rem rustup is on PATH only in new windows; call it by its full path.
set RUSTUP=%USERPROFILE%\.cargo\bin\rustup.exe
if exist "%RUSTUP%" (
    "%RUSTUP%" default stable-x86_64-pc-windows-msvc
    "%RUSTUP%" component add clippy rustfmt
) else (
    echo rustup was not found at %RUSTUP%; open a new cmd window and run this script again.
    exit /b 1
)

echo.
echo Done. Open a new terminal so PATH changes apply, then run scripts/setup-wsl.sh in WSL.
