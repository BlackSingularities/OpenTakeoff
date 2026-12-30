# Third-party notices

OpenTakeoff is licensed under the Apache License 2.0 (see `LICENSE` and `NOTICE`).
It builds on third-party software and data distributed under their own terms, listed
below. This summary is informational; each component's own licence text governs.

## Runtime libraries

| Component | Where | Licence |
|---|---|---|
| [Slint](https://slint.dev/) (Windows UI toolkit) | `desktop/` | GPLv3 / Royalty-free / commercial — see note below |
| [MapLibre GL Native (Android)](https://github.com/maplibre/maplibre-native) | `app/` | BSD-2-Clause |
| [Jetpack Compose, AndroidX, Kotlin stdlib/coroutines/serialization](https://developer.android.com/) | `app/` | Apache-2.0 |
| [OkHttp](https://square.github.io/okhttp/) | `app/` | Apache-2.0 |
| Rust crates (tungstenite, ureq, serde, serde_json, flate2, zip, chrono, image, tiny-skia, skia-safe, windows, …) | `desktop/` | MIT / Apache-2.0 / BSD (per crate; see each crate's repository) |
| Microsoft SimConnect (`SimConnect.dll`) | `desktop/vendor/` | Microsoft Flight Simulator SDK redistributable |

### Slint attribution

Slint is used under its royalty-free desktop-application licence, which requires
the acknowledgement **"Made with Slint"** in the product. OpenTakeoff shows it in
Settings → About. If the project is instead distributed under Slint's GPLv3 option,
the combined work's source is available in this repository. Confirm the chosen Slint
licence track before each public release: https://slint.dev/terms-and-conditions

## Fonts

| Font | Licence |
|---|---|
| [B612 / B612 Mono](https://github.com/polarsys/b612) | SIL Open Font License 1.1 |
| [IBM Plex Sans Condensed](https://github.com/IBM/plex) | SIL Open Font License 1.1 |

## Icons

- [Lucide](https://lucide.dev/) line icons (`desktop/app/ui/icons/`) — ISC License
  (see `desktop/app/ui/icons/LICENSE`).

## Data sources (fetched at runtime, not bundled)

| Data | Source | Licence |
|---|---|---|
| METAR, TAF, SIGMET, PIREP | aviationweather.gov Data API | public domain (NOAA) |
| Airports, runways, frequencies, navaids | OurAirports | public domain |
| Airport layouts (taxiways, stands) | OpenStreetMap via Overpass API | ODbL |
| Winds/temperatures aloft, elevation | Open-Meteo | CC BY 4.0 |
| Base map tiles and buildings | OpenFreeMap / Esri / OpenStreetMap | ODbL / Esri terms |
| Precipitation radar | RainViewer | RainViewer terms |
| Charts (USA) | FAA d-TPP | public domain |

Map tile providers (Esri, OpenStreetMap, OpenFreeMap, RainViewer) require their
attribution to be shown; OpenTakeoff displays it on the relevant map views.
