# Installing UpdateHub

## System Requirements

- **Operating System**: Windows 10 (1903+) or Windows 11 (64-bit / `x86_64`)
- **Graphics**: Any DirectX 12 or Vulkan capable GPU (integrated or discrete)
- **Windows Package Manager (WinGet)**: Included by default on Windows 11 and modern Windows 10 builds.
  - If WinGet is missing, install **App Installer** (*Instalador de Aplicativo*) from the Microsoft Store or from the official [microsoft/winget-cli Releases](https://github.com/microsoft/winget-cli/releases).

## Portable Release (ZIP)

1. Download the latest `UpdateHub-vX.Y.Z-windows-x64.zip` from the GitHub **Releases** page.
2. Verify the SHA-256 checksum against `SHA256SUMS.txt`:
   ```powershell
   Get-FileHash .\UpdateHub-v1.1.0-windows-x64.zip -Algorithm SHA256
   ```
3. Extract the archive to a permanent folder (e.g., `C:\Tools\UpdateHub\`).
4. Run `updatehub.exe`.

## Data & Logs Location

By default, UpdateHub stores its SQLite database (`updatehub.db`) and daily diagnostic logs in:

```text
%LOCALAPPDATA%\UpdateHub\UpdateHub\data\
```

You can relocate this directory at any time inside **Settings → Storage & Diagnostics**.

## Windows Startup

To start UpdateHub automatically when signing in to Windows, enable **Launch UpdateHub at Windows startup** in **Settings**. This writes a standard user-level entry under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` without requiring administrator rights.
