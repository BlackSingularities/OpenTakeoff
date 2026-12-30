# Security policy

## Reporting a vulnerability

Please report security issues privately to **kontakt@redzikowski.com** with
"OpenTakeoff security" in the subject. Include the version, platform
(Windows/Android), steps to reproduce and impact. Please do not open a public
issue for undisclosed vulnerabilities.

If GitHub private vulnerability reporting is enabled for this repository, you may
also use *Security → Report a vulnerability*.

Expect an acknowledgement within a few days. Fixes ship in the regular release
channel (a `vX.Y.Z` tag builds the Android APK and the Windows installer).

## Scope and threat model

OpenTakeoff talks only to free, public, keyless data sources and, on the local
network, between the Windows app and phones/second PCs. There are no accounts and
no server operated by the project beyond the update/feedback endpoint on
`redzikowski.com`.

The most security-relevant component is the **Link server** (Windows app, TCP 47810
+ UDP 47811) that phones connect to over the LAN:

- Phones pair with a 6-digit code shown in the app, then reuse a 24-byte random token.
- The server binds to the local network; treat anyone on the same Wi-Fi as potentially
  able to reach it. Pairing is rate-limited per IP and globally; unpaired peers cannot
  send commands.
- The WebSocket endpoint rejects browser-origin connections (no `Origin` header is sent
  by the real apps) to reduce DNS-rebinding/CSRF risk from a web page on the same LAN.
- Use "Unieważnij sparowania" (revoke) to drop a lost or untrusted device; this now
  disconnects any live session for that device immediately.

Updates are delivered over HTTPS and verified: the Windows installer against
`SHA256SUMS.txt`, and the Android APK by the system installer's signature check.

## Supported versions

Only the latest released version is supported. Please update before reporting.
