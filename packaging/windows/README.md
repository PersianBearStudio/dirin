# Windows installer (beta)

`dirin.nsi` builds the offline Windows installer with NSIS 3.10. It packages
`client/Dirin-Client.ps1`, `client/Dirin-Client.bat`, `client/README-fa.txt`,
`dirin.ico`, and the pinned WireGuard 1.1.1 MSI.

Build from the repository root:

```bash
MAKENSIS=/path/to/makensis.exe bash packaging/build-windows-installer.sh
```

`build-windows-installer.sh` downloads the official WireGuard MSI to `build/`
and checks its SHA-256 (`7bfed60ad61b785c914b38b61555a975488e1d3ec472dbfb2fcdf498fca75242`)
before compiling. The output is `dist/setup.exe` (git-ignored); publish it as
`Dirin-<version>-Setup.exe`.

When `MAKENSIS` ends in `.exe` the script runs it through Wine, which is how
the 1.0.2 installer was built on Linux. A native `makensis` on `PATH` works
too.

WireGuard detection in the installer, in order:

1. a `WireGuardTunnel$*` service key under
   `HKLM\System\CurrentControlSet\Services` (read directly from the registry);
2. `wireguard.exe` inside `Program Files\WireGuard`;
3. the MSI uninstall registration (advisory only).

If any signal fires, the existing WireGuard install is left untouched and
`install-log.txt` records which signal matched. A bare `WireGuard` folder is
not a signal. The MSI is installed silently only when no signal fires.
