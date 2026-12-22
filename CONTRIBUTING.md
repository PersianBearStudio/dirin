# Contributing to Dirin

Thanks for looking. Dirin is small on purpose, and the fastest way to help is to
file a precise issue.

## Before you open an issue

- Run `python3 -m pytest -q tests` and paste the summary line.
- On Linux, include `firewall-cmd --state`, `systemctl status wg-quick@wg0`,
  and your distribution name. **Never paste a private key**; replace anything
  between `PrivateKey =` and the line end with `<hidden>`.
- On Windows, include the output of
  `powershell -File Dirin-Client.ps1 -Status`.

## Changing code

1. Keep the layering: `dirin/` never imports Tk except in `ui.py`, and nothing
   in `dirin/` assumes it is root. Privileged work belongs in `dirin/hostops.py`
   and is only reached through `host/dirin-root.py`.
2. Any change to the share-code layout or the config format needs a version
   bump in `dirin/sharecode.py` and an entry in `CHANGELOG.md`.
3. Add a test under `tests/` for anything that can be tested without a network
   or a running tunnel.
4. Run `python3 -m compileall -q dirin host` and the tests before sending a
   patch.

## Style

- Standard library only. Dirin must install with nothing but Python 3.10+ and
  WireGuard.
- Comments explain *why*, not *what*.
- UI strings are Persian; code and commit messages are English.

## Persian users

اگر فارسی زبانت است و Dirin را روی توزیع یا مودم خاصی امتحان کردی، خیلی
خوب است اگر نتیجه را در یک issue بنویسی: نام توزیع، نسخه‌ی firewalld یا nftables،
اینکه پورت‌فوروارد روی مودم دستی انجام شد یا نه، و متن خطای دقیق. همین‌ها
نقشه‌ی راه را از حدس به واقعیت تبدیل می‌کنند.
