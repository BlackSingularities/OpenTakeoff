# Security policy

## Reporting a vulnerability

Please report security issues privately to **kontakt@redzikowski.com** with
"OpenTakeoff security" in the subject. Include the version, platform
(Windows/Android), steps to reproduce and impact. Please do not open a public
issue for undisclosed vulnerabilities.

If GitHub private vulnerability reporting is enabled for this repository, you may
also use *Security → Report a vulnerability*.

Fixes ship in the regular release channel (a `vX.Y.Z` tag builds the Android APK and
the Windows installer).

## Scope and threat model

OpenTakeoff talks only to free, public, keyless data sources and, on the local
network, between the Windows app and phones/second PCs. There are no accounts and
no server operated by the project beyond the update/feedback endpoint on
`redzikowski.com`.

The most security-relevant component is the **Link server** (Windows app, TCP 47810
+ UDP 47811) that phones connect to over the LAN:

- Phones pair with a one-time 6-digit code shown in the app, then reuse a random
  24-byte token. The code changes after every successful pairing.
- The server listens on all interfaces; assume anyone on the same network can reach it.
  Traffic, including the token, is **not encrypted**, so use it on networks you trust.
- Five failures block an address for 60 s. Thirty wrong codes in a minute from any
  addresses block pairing by code for 60 s and replace the code. Unpaired peers cannot
  send commands.
- At most 64 connections at once, 16 from one address.
- WebSocket connections carrying an `Origin` header (web pages) are rejected; the real
  apps do not send one.
- Revoking a device ("Unieważnij") also closes its live session.

Updates are downloaded over HTTPS and checked against the release's `SHA256SUMS.txt` on
both platforms. The sums come from the same place as the files, so they detect damaged
downloads, not a compromised release. On Android the system also checks the APK signature.
The Windows installer is signed only when a certificate is configured in the release
workflow; the 3.14.3 installer is unsigned.

## Supported versions

Only the latest released version is supported. Please update before reporting.
