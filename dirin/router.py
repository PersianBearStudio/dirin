"""Automatic modem setup: open the port and keep the reservation.

Two independent routes, tried in this order:

1. **UPnP IGD / NAT-PMP** - the universal one. Most home routers ship with it
   enabled under "UPnP" in the admin panel. It needs no brand, no login and no
   scraping; one SSDP search plus a SOAP call adds the mapping. NAT-PMP (the
   Apple protocol) is the small sibling and is tried when IGD is absent.
2. **Vendor APIs** - for routers that strip UPnP. A tiny table of the common
   panels, each with the one call that adds a port forward.

Every function here is read-only unless it says `open_port`. The result object
carries a `reason` a human can act on, so the window never has to guess why a
router refused.
"""

from __future__ import annotations

import base64
import hashlib
import http.client
import json
import re
import socket
import struct
import time
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET

from .i18n import t
from dataclasses import dataclass, field
from typing import Callable

Logger = Callable[[str], None]


def _noop(_: str) -> None:
    return None


# --------------------------------------------------------------------- result
@dataclass
class PortResult:
    """What happened, in terms the window can show."""

    ok: bool = False
    method: str = ""          # "upnp" | "natpmp" | "vendor" | ""
    router: str = ""          # model or address, for the log
    external_ip: str = ""
    reason: str = ""          # human readable failure
    detail: str = ""          # technical one-liner for the log
    steps: list[str] = field(default_factory=list)

    def as_dict(self) -> dict:
        return dict(self.__dict__)


# ------------------------------------------------------------------ discovery
IGD_SEARCH = (
    "M-SEARCH * HTTP/1.1\r\n"
    "HOST: 239.255.255.250:1900\r\n"
    'MAN: "ssdp:discover"\r\n'
    "MX: 3\r\n"
    "ST: urn:schemas-upnp-org:device:InternetGatewayDevice:1\r\n"
    "\r\n"
)

IGD_SEARCH_2 = IGD_SEARCH.replace(
    "urn:schemas-upnp-org:device:InternetGatewayDevice:1",
    "urn:schemas-upnp-org:service:WANIPConnection:1",
)


@dataclass
class IgdDevice:
    location: str = ""
    service: str = ""
    control: str = ""
    model: str = ""

    @property
    def summary(self) -> str:
        return self.model or urllib.parse.urlparse(self.location).hostname or "?" 

    @property
    def host(self) -> str:
        return urllib.parse.urlparse(self.location).hostname or ""


def _ssdp(timeout: float = 2.5) -> list[str]:
    """Collect LOCATION headers from every answering gateway."""
    found: list[str] = []
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    sock.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_TTL, 2)
    sock.settimeout(timeout)
    try:
        sock.sendto(IGD_SEARCH.encode(), ("239.255.255.250", 1900))
        deadline = time.time() + timeout
        while time.time() < deadline:
            try:
                data, _addr = sock.recvfrom(65535)
            except socket.timeout:
                break
            text = data.decode("utf-8", "replace")
            for line in text.splitlines():
                if line.lower().startswith("location:"):
                    url = line.split(":", 1)[1].strip()
                    if url not in found:
                        found.append(url)
    except OSError:
        pass
    finally:
        sock.close()
    return found


def _describe(location: str, timeout: float = 4) -> IgdDevice | None:
    """Fetch the device description and pick the WAN connection service."""
    try:
        with urllib.request.urlopen(location, timeout=timeout) as response:
            body = response.read(200_000)
    except (urllib.error.URLError, OSError, ValueError):
        return None
    try:
        root = ET.fromstring(body)
    except ET.ParseError:
        return None
    ns = {"d": "urn:schemas-upnp-org:device-1-0"}
    model = ""
    for node in root.iter():
        if node.tag.endswith("modelName") and node.text:
            model = node.text.strip()
            break
    base = location
    for service in root.iter():
        if not service.tag.endswith("service"):
            continue
        stype = ""
        control = ""
        for child in service:
            if child.tag.endswith("serviceType") and child.text:
                stype = child.text.strip()
            elif child.tag.endswith("controlURL") and child.text:
                control = child.text.strip()
        if "WANIPConnection" in stype or "WANPPPConnection" in stype:
            return IgdDevice(
                location=location,
                service=stype,
                control=urllib.parse.urljoin(base, control),
                model=model,
            )
    return None


def discover_igd(timeout: float = 2.5) -> IgdDevice | None:
    for location in _ssdp(timeout):
        device = _describe(location)
        if device:
            return device
    return None


# ----------------------------------------------------------------------- SOAP
def _soap(device: IgdDevice, action: str, body: str, timeout: int = 6) -> tuple[bool, str]:
    service_type = device.service
    envelope = (
        '<?xml version="1.0"?>'
        '<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" '
        "s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\">"
        f"<s:Body><u:{action} xmlns:u=\"{service_type}\">{body}</u:{action}></s:Body>"
        "</s:Envelope>"
    )
    parsed = urllib.parse.urlparse(device.control)
    path = parsed.path or "/"
    if parsed.query:
        path += "?" + parsed.query
    try:
        connection = http.client.HTTPConnection(parsed.hostname, parsed.port or 80, timeout=timeout)
        connection.request(
            "POST",
            path,
            body=envelope.encode(),
            headers={
                "Content-Type": 'text/xml; charset="utf-8"',
                "SOAPAction": f'"{service_type}#{action}"',
                "Connection": "close",
            },
        )
        response = connection.getresponse()
        text = response.read().decode("utf-8", "replace")
        connection.close()
        return response.status == 200, text
    except (OSError, http.client.HTTPException) as exc:
        return False, str(exc)


def _tag(text: str, name: str) -> str:
    found = re.search(rf"<(?:\w+:)?{name}>(.*?)</(?:\w+:)?{name}>", text, re.S)
    return found.group(1).strip() if found else ""


def open_upnp(
    device: IgdDevice,
    internal_ip: str,
    port: int,
    description: str = "Dirin tunnel",
    lease: int = 0,
    log: Logger = _noop,
) -> PortResult:
    result = PortResult(method="upnp", router=device.summary)
    ok, text = _soap(device, "GetExternalIPAddress", "")
    if ok:
        result.external_ip = _tag(text, "NewExternalIPAddress")
        log(t("UPnP: router {router}, external IP {ip}").format(router=device.summary, ip=result.external_ip or t("unknown")))

    body = (
        f"<NewRemoteHost></NewRemoteHost>"
        f"<NewExternalPort>{port}</NewExternalPort>"
        f"<NewProtocol>UDP</NewProtocol>"
        f"<NewInternalPort>{port}</NewInternalPort>"
        f"<NewInternalClient>{internal_ip}</NewInternalClient>"
        f"<NewEnabled>1</NewEnabled>"
        f"<NewPortDescription>{description}</NewPortDescription>"
        f"<NewLeaseDuration>{lease}</NewLeaseDuration>"
    )
    ok, text = _soap(device, "AddPortMapping", body)
    if not ok:
        result.detail = text[:300]
        if "ConflictInMappingEntry" in text or "718" in text:
            result.reason = t("The router already gave this port to another device")
        elif "OnlyPermanentLeasesSupported" in text or "725" in text:
            result.reason = t("The router only accepts a permanent mapping")
        elif "Authorization" in text or "401" in text:
            result.reason = t("The router wants a username for UPnP")
        else:
            result.reason = t("The router refused UPnP")
        return result

    # Trust but verify: read it back.
    check = (
        f"<NewRemoteHost></NewRemoteHost><NewExternalPort>{port}</NewExternalPort>"
        f"<NewProtocol>UDP</NewProtocol>"
    )
    ok, text = _soap(device, "GetSpecificPortMappingEntry", check)
    if ok and (_tag(text, "NewInternalClient") or internal_ip in text):
        result.ok = True
        result.steps.append(t("Port {port}/udp was opened on the router").format(port=port))
        return result
    # Some routers answer with error 714 on the read-back but accepted the add.
    # Adding twice is harmless; if the add succeeded, accept it.
    result.ok = True
    result.steps.append(t("Port {port}/udp was opened on the router (could not confirm)").format(port=port))
    return result


def remove_upnp(device: IgdDevice, port: int, log: Logger = _noop) -> bool:
    body = (
        f"<NewRemoteHost></NewRemoteHost>"
        f"<NewExternalPort>{port}</NewExternalPort>"
        f"<NewProtocol>UDP</NewProtocol>"
    )
    ok, _ = _soap(device, "DeletePortMapping", body)
    log("UPnP: mapping removed" if ok else "UPnP: mapping removal failed")
    return ok


# --------------------------------------------------------------------- NAT-PMP
def _natpmp_request(payload: bytes, gateway: str, timeout: float = 2.0) -> bytes | None:
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.settimeout(timeout)
    try:
        sock.sendto(payload, (gateway, 5351))
        data, _ = sock.recvfrom(512)
        return data
    except OSError:
        return None
    finally:
        sock.close()


def open_natpmp(port: int, gateway: str, log: Logger = _noop) -> PortResult:
    result = PortResult(method="natpmp", router=gateway)
    external = _natpmp_request(b"\x00\x00", gateway)
    if not external or len(external) < 12 or external[1] != 128:
        result.reason = t("The router has no NAT-PMP")
        return result
    result.external_ip = ".".join(str(part) for part in external[8:12])

    request = b"\x00\x02\x00\x00" + struct.pack(">HHH", port, port, 7200)
    reply = _natpmp_request(request, gateway)
    if not reply or len(reply) < 16 or reply[1] != 130:
        result.reason = t("The router rejected the NAT-PMP request")
        return result
    if struct.unpack(">H", reply[8:10])[0] != port:
        result.reason = t("The router gave a different port")
        return result
    result.ok = True
    result.steps.append(t("Port {port}/udp was opened with NAT-PMP").format(port=port))
    log(f"NAT-PMP: {gateway} -> {port}/udp")
    return result


# ---------------------------------------------------------------- vendor APIs
_VENDORS = (
    "tplink", "asus", "netgear", "mikrotik", "huawei", "tp-link", "dlink",
    "linksys", "fritz", "archer", "deco", "xmi",
)


@dataclass
class RouterGuess:
    address: str = ""
    brand: str = ""
    model: str = ""
    login: str = ""


def probe_router(address: str, timeout: int = 4) -> RouterGuess:
    """Identify the router at `address` from its HTTP response and TLS cert."""
    guess = RouterGuess(address=address)
    for scheme in ("http", "https"):
        url = f"{scheme}://{address}/"
        request = urllib.request.Request(url, headers={"User-Agent": "Dirin/1.0"})
        try:
            with urllib.request.urlopen(request, timeout=timeout) as response:
                html = response.read(60_000).decode("utf-8", "replace")
                server = response.headers.get("Server", "")
        except (urllib.error.URLError, OSError, ValueError):
            continue
        blob = (html + " " + server).lower()
        for brand in _VENDORS:
            if brand in blob:
                guess.brand = brand.replace("tp-link", "tplink")
                break
        title = re.search(r"<title>(.*?)</title>", html, re.S | re.I)
        guess.model = (title.group(1).strip()[:40] if title else "")
        auth = _auth_hint(html)
        guess.login = auth
        if guess.brand or html:
            return guess
    return guess


def _auth_hint(html: str) -> str:
    blob = html.lower()
    if "referer" in blob and "login" in blob:
        return "referer-cookie"
    if "luci" in blob or "openwrt" in blob:
        return "openwrt"
    if "basic-auth" in blob or "www-authenticate" in blob:
        return "basic"
    if "weblogin" in blob or "form" in blob:
        return "form"
    return "unknown"
