# Contributing to Dirin

Thanks for looking. Dirin is a small Rust workspace, and the fastest way to
help is to file a precise issue or send a focused patch.

## Before you open an issue

- Run `xvfb-run -a cargo test --workspace --exclude dirin-app` (or
  `cargo test --workspace --exclude dirin-app` on a machine with a display) and
  paste the summary lines.
- On Linux, include your distribution, `firewall-cmd --state` (if firewalld is
  installed), `systemctl status wg-quick@dirin0` (replace the interface name
  with your setting) and the Diagnostics page results. **Never paste a private
  key**; replace anything between `PrivateKey =` and the line end with
  `<hidden>`.
- On Windows, mention the Windows version and the installer log. Remember the
  Windows build is beta.

## Changing code

1. Keep the layering:
   - `crates/dirin-core` is the library: no UI toolkit, no root assumption.
     Privileged operations are described in `hostops.rs` and executed by
     `dirin-helper`.
   - `crates/dirin-app` is the native Rust iced UI (`main.rs`, `views.rs`,
     `theme.rs`, `icons.rs`, `i18n.rs`); it talks to `dirin-core` directly.
   - `crates/dirin-helper` performs privileged work (WireGuard, firewall,
     watcher).
   - `crates/dirin-mcp` is a thin stdio wrapper around `dirin_core::mcp`.
2. Keep Linux and Windows behaviour aligned: change both firewall branches or
   the shared helper when a rule changes, and keep the Windows beta label until
   Windows is verified.
3. Any change to the share-code layout, config format or MCP tool schema needs
   an entry in `CHANGELOG.md` and tests under `crates/dirin-core/tests/`.
4. Run before sending a patch:

   ```bash
   cargo check --workspace
   xvfb-run -a cargo test --workspace --exclude dirin-app
   ```

   Build the `.deb` with `bash packaging/build-deb.sh` if you touched
   packaging, and keep generated `target/`, `dist/` and `build/` out of
   commits.

## Style

- Rust 2021, `rustfmt` defaults; avoid new dependencies unless they are needed
  on both platforms.
- Comments explain *why*, not *what*.
- UI strings use the inline English/Persian helper in `i18n.rs` (English is
  the default; Persian is RTL and opt-in); code, commit messages and docs are
  English, with `README.fa.md` mirroring the English README.
- Never commit keys, `*.conf`, `secrets.ini`, `state.json`, logs or build
  artifacts. D2 test fixtures contain deterministic test keys only.

## Persian users

اگر فارسی زبانت هستی و دیرین را روی توزیع، مودم یا دستگاه ویندوزی خاصی
آزمایش کردی، خیلی خوب است اگر نتیجه را در یک issue بنویسی: نام توزیع/نسخهٔ
ویندوز، firewalld یا nftables یا فایروال ویندوز، اینکه پورت‌فوروارد دستی بود یا
UPnP/NAT-PMP کار کرد، و متن خطای دقیق. همین‌ها نقشهٔ راه را از حدس به واقعیت
تبدیل می‌کنند.
