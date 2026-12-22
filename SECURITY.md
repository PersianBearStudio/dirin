# Security

## What Dirin protects

The tunnel itself is WireGuard: modern cryptography (Curve25519, ChaCha20-Poly1305,
BLAKE2s), authenticated end to end, and it fails closed. Someone who does not
hold the right key gets nothing, no matter what they send.

The share code carries only a public address and a port, plus a
checksum keyed by the **host's public key**. It is proof of shape, not a secret:
anybody who has seen a Dirin config can produce a code for their own address.
That is intended, because a forged code can only redirect a client, and the
WireGuard handshake still has to succeed with the right public key.

## Where the secrets live

| File | Contains | Permissions |
| --- | --- | --- |
| `~/.config/dirin/state.json` | both private keys | `0600`, directory `0700` |
| `~/.config/dirin/secrets.ini` | optional router password | `0600` |
| `/etc/wireguard/<iface>.conf` | host private key | `0600`, directory `0700` |
| `C:\ProgramData\Dirin\dirin.conf` | client private key | Administrators and SYSTEM only |

The Windows bundle you hand to a friend is a **credential**. Send it over a
channel you trust and tell them to delete the zip afterwards. Revoking it means
generating a new peer key (`Dirin` → new identity) and sending a new bundle;
there is no remote kill switch, because there is no server.

Never commit a `.conf`, a `state.json`, or anything under `dist/` to git. The
repository's `.gitignore` already covers these, but check before pushing.

## What Dirin does not do

- It does not hide your traffic from your ISP and it is not an anonymity tool.
- It does not authenticate websites inside the tunnel. Services on the host are
  reachable by anyone who holds the config, so keep logins on them strong.
- It does not defend against someone who already has root on the host.

## Reporting a problem

Open a private security advisory on the GitHub repository, or contact
PersianBear Studio directly. Please do not open a public issue for a
vulnerability. Include the affected version, the platform, and enough steps to
reproduce it without exposing your own keys.
