# Security

## What Dirin protects

The tunnel itself is WireGuard: modern cryptography (Curve25519, ChaCha20-Poly1305,
BLAKE2s), authenticated end to end, and it fails closed. Someone who does not
hold the right key gets nothing, no matter what they send.

The messenger runs inside that tunnel. Its handshake authenticates each link
with an HMAC-SHA256 proof derived (HKDF) from both WireGuard public keys and the
tunnel subnet, so a peer without the matching keys cannot inject messages. Both
host and guest listeners bind only to the tunnel address, not to the LAN or
public interface. The host relays guest-to-guest frames.

Share codes come in two shapes:

- **D2** codes carry a complete profile, including a **private key**. Treat a
  D2 code like a password and send it only to the person it was made for.
- **D1** codes carry only an address and port plus a checksum keyed by the
  host public key. They are used to update an existing profile's endpoint and
  still require the host public key and the guest's own key.

## Where the secrets live

| File | Contains | Permissions |
| --- | --- | --- |
| `~/.config/dirin/state.json` | host and guest private keys, peers | `0600`, directory `0700` |
| `~/.config/dirin/secrets.ini` | optional router password | `0600` |
| `~/.config/dirin/guest/dirin-guest.conf` | guest private key | `0600` |
| `/etc/wireguard/<iface>.conf` | host private key | `0600`, directory `0700` |
| `%APPDATA%\dirin\` on Windows | same files as above | user profile ACLs |
| `C:\ProgramData\Dirin\dirin.conf` (legacy bundle location) | client private key | Administrators and SYSTEM only |

Received messenger files are written to `~/Downloads/Dirin` (override
`DIRIN_RECEIVED_DIR`). Chat messages stay in memory for the session (up to 500
entries) and are not persisted. The MCP simulated-LAN bus stores room messages,
presence and shared files under the Dirin config directory (`mcp_lan`,
override `DIRIN_MCP_LAN_DIR`); anything that can read that directory can read
those rooms, so treat it as local-only.

The Windows bundle you hand to a friend is a **credential**. Send it over a
channel you trust and tell them to delete it afterwards. Revoking a person means
removing them in the People page and generating a new peer; there is no remote
kill switch, because there is no server.

Never commit a `.conf`, a `state.json`, `secrets.ini`, or anything under
`target/`, `build/` or `dist/` to git. The repository's `.gitignore` covers
these, but check before pushing. Redact `PrivateKey =` lines before sharing logs
or configs.

## Firewall and router handling

The helper opens only the rules Dirin needs: the WireGuard UDP port, the
messenger TCP port on the tunnel interface (host and guest), and
forwarding/masquerade only when LAN sharing or Route All is enabled. It removes
stale `80/tcp` and `443/tcp` rules in the firewalld `dirin` zone. Router
credentials are stored locally for the settings UI; automatic port opening uses
UPnP IGD/NAT-PMP, and brand-specific router login APIs are not implemented.

## What Dirin does not do

- It does not hide your traffic from your ISP and it is not an anonymity tool.
- It does not authenticate websites inside the tunnel. Services on the host are
  reachable by anyone who holds a config, so keep logins on them strong.
- It does not defend against someone who already has root/administrator on the
  host.
- The simulated LAN (`lan_*` MCP tools) is not a security boundary; it is a
  local coordination directory for agents.
- The Windows build is beta and its firewall, audio and screen paths have not
  been verified on a real Windows machine yet.

## Reporting a problem

Open a private security advisory on the GitHub repository, or contact
PersianBearStudio directly. Please do not open a public issue for a
vulnerability. Include the affected version, the platform, and enough steps to
reproduce it without exposing your own keys.
