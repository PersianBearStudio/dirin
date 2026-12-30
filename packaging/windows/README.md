# Windows installer (beta)

`dirin.nsi` builds the offline Windows installer with NSIS 3.10. The new
Dirin is a single Rust/Tauri application (`dirin.exe`) with two helpers in the
same folder:

- `dirin-helper.exe` — the elevated helper for WireGuard, firewall rules and
  the guest tunnel;
- `dirin-mcp.exe` — the MCP stdio server for AI agents;
- `README-fa.txt` — the Persian quick guide.

It also bundles the pinned WireGuard 1.1.1 MSI. WebView2 is required; Windows
10/11 normally ships it already (install the Evergreen runtime if the window
stays blank).

## Build on Windows

In PowerShell or Git Bash from the repository root:

```bash
cargo build --release --locked -p dirin-app -p dirin-helper -p dirin-mcp
bash packaging/build-windows-installer.sh
```

The script copies `target/release/*.exe` to `build/windows/`, downloads and
checks the official WireGuard MSI, and runs NSIS to produce
`dist/setup.exe`. Publish it as `Dirin-<version>-Setup.exe`.

## Build on Linux

Real Windows binaries cannot be produced without a Windows Rust toolchain
(`x86_64-pc-windows-gnu` needs MinGW-w64, and Tauri's WebView2 crates are
checked against Windows headers). Build the `.exe` files in CI (see
`.github/workflows/windows-beta.yml`) or on a Windows machine, put them in
`build/windows/`, then run:

```bash
MAKENSIS=/path/to/makensis.exe bash packaging/build-windows-installer.sh
```

On Windows (Git Bash/MSYS/Cygwin) the script runs `makensis.exe` directly. On
Linux, when `MAKENSIS` ends in `.exe` the script runs it through Wine; a native
`makensis` on `PATH` works too.

WireGuard detection in the installer, in order:

1. a `WireGuardTunnel$*` service key under
   `HKLM\System\CurrentControlSet\Services` (read directly from the registry);
2. `wireguard.exe` inside `Program Files\WireGuard`;
3. the MSI uninstall registration (advisory only).

If any signal fires, the existing WireGuard install is left untouched and
`install-log.txt` records which signal matched. A bare `WireGuard` folder is
not a signal. The MSI is installed silently only when no signal fires.

The Windows build is beta: the Rust code is shared with Linux and the helper
uses `netsh`/`wireguard.exe`/PowerShell, but it has not been run on a Windows
machine in this environment yet.
