<p align="center">
  <img src="assets/icon.png" width="96" height="96" alt="UpdateHub Logo" />
</p>

<h1 align="center">UpdateHub</h1>

<p align="center">
  <strong>🇧🇷 Gerenciador universal de atualizações de programas para Windows, 100% em Rust.</strong><br/>
  <strong>🇺🇸 Universal software update manager for Windows, 100% native Rust.</strong>
</p>

<p align="center">
  <a href="https://github.com/nexora-sudo/UpdateHub/releases/latest"><b>⬇️ Download / Baixar (.exe)</b></a>
  &nbsp;•&nbsp; <a href="#-português-brasil">Português</a>
  &nbsp;•&nbsp; <a href="#-english">English</a>
</p>

---

## 🇧🇷 Português (Brasil)

**UpdateHub** é um aplicativo desktop nativo para **Windows 10/11 (x64)** que centraliza a detecção de programas instalados, a verificação de atualizações, atualizações individuais ou em lote e o histórico completo — tudo em uma interface moderna, rápida e leve. Escrito **exclusivamente em Rust** (sem Electron, sem Chromium, sem JavaScript).

### ✨ Recursos
- **Detecção unificada** de programas via Registro do Windows (HKLM 64/32-bit e HKCU), **WinGet** e Microsoft Store/MSIX, sem duplicatas.
- **Integração real com o WinGet**: atualizações individuais ou em lote, progresso em tempo real, códigos de erro oficiais e **verificação da versão instalada após a atualização**.
- **Interface Fluent** (egui + wgpu) com tema Escuro/Claro/Sistema e idiomas **Português**, **English** e **简体中文**.
- **Histórico** de atualizações e verificações em **SQLite** (WAL, migrações e recuperação automática de banco corrompido).
- **Notificações nativas do Windows**, verificação automática agendada e inicialização com o Windows.
- **Atualizador próprio do UpdateHub** (separado do atualizador de apps de terceiros) via **GitHub Releases**, com canais **Estável** e **Experimental**, `UPDATE LOG` e validação de integridade **SHA-256**.

### 📥 Instalação
1. Baixe `updatehub.exe` (ou o `.zip`) na página de [Releases](https://github.com/nexora-sudo/UpdateHub/releases/latest).
2. *(Opcional)* Confira o hash SHA-256 com `SHA256SUMS.txt`:
   ```powershell
   Get-FileHash .\updatehub.exe -Algorithm SHA256
   ```
3. Execute `updatehub.exe`. Não requer instalação nem privilégios de administrador.

> O WinGet já vem no Windows 11 e em versões recentes do Windows 10 (pacote *Instalador de Aplicativo*).

### 🔒 Segurança
Identificadores de pacote validados por allowlist, nenhuma execução via shell, fontes personalizadas somente HTTPS (apenas metadados), assinaturas digitais e UAC do Windows preservados, e atualizações do próprio app verificadas por SHA-256.

### 🛠️ Compilar
```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release   # target\release\updatehub.exe
```
Mais detalhes em [docs/BUILDING.md](docs/BUILDING.md) e [docs/INSTALL.md](docs/INSTALL.md).

---

## 🇺🇸 English

**UpdateHub** is a native desktop app for **Windows 10/11 (x64)** that centralizes installed-software discovery, update checks, single or batch updates, and a full audit history — in a fast, lightweight, modern UI. Written **exclusively in Rust** (no Electron, no Chromium, no JavaScript).

### ✨ Features
- **Unified discovery** from the Windows Registry (HKLM 64/32-bit and HKCU), **WinGet**, and Microsoft Store/MSIX — deduplicated.
- **Real WinGet integration**: single or batch updates, live progress, official exit-code mapping, and **post-update installed-version verification**.
- **Fluent UI** (egui + wgpu) with Dark/Light/System themes and **Português** / **English** / **简体中文** localization.
- **History** of updates and scans in **SQLite** (WAL, migrations, automatic corrupt-database recovery).
- **Native Windows notifications**, scheduled background checks, and launch-at-startup.
- **UpdateHub's own updater** (fully separate from the third-party app updater) via **GitHub Releases**, with **Stable** and **Experimental** channels, an `UPDATE LOG`, and **SHA-256** integrity validation.

### 📥 Installation
1. Download `updatehub.exe` (or the `.zip`) from the [Releases](https://github.com/nexora-sudo/UpdateHub/releases/latest) page.
2. *(Optional)* Verify the SHA-256 hash against `SHA256SUMS.txt`:
   ```powershell
   Get-FileHash .\updatehub.exe -Algorithm SHA256
   ```
3. Run `updatehub.exe`. No installer and no administrator rights required.

> WinGet ships with Windows 11 and recent Windows 10 builds (*App Installer* package).

### 🔒 Security
Allowlist-validated package IDs, no shell execution, HTTPS-only custom sources (metadata only), Windows digital signatures and UAC preserved, and self-updates verified with SHA-256.

### 🛠️ Build
```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release   # target\release\updatehub.exe
```
See [docs/BUILDING.md](docs/BUILDING.md) and [docs/INSTALL.md](docs/INSTALL.md).

---

## 📄 License / Licença
[MIT](LICENSE)
