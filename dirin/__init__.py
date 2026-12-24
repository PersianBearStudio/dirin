"""Dirin - a self-hosted way to reach your own network from anywhere.

No account, no cloud relay, no third-party server. Just a WireGuard tunnel
between your computer and the other person's, plus a short share code that
tells their app where to connect.

Modules:

    paths      where the config, keys and logs live
    keys       WireGuard key generation
    wgconf     the tiny .conf format
    sharecode  the short code that carries an IP and port
    netinfo    what our public address is, and whether it is reachable
    settings   user settings (ini)
    state      keys and remembered facts (json, 0600)
    hostops    the root side: config file, service, firewall, NAT
    router     optional router automation (port forward, DHCP reservation)
    engine     the workflow shared by the window and the background watcher
"""

__version__ = "1.0.1"
APP_NAME = "Dirin"
APP_TAGLINE = "شبکه‌ی خودت، از هر جا"
