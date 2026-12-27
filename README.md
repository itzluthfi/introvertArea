# Introvert

Unified lightweight media hub built with **Rust (`axum` + `tokio` + `reqwest`)** and an embedded zero-bundler glass UI (`static/index.html`).

## Sources Integrated
- **Anime:** Otakudesu & Samehadaku (ongoing, completed, movies, release schedule, genre filter, pagination, server/quality switcher, Filedon direct MP4 extraction + Download)
- **Donghua:** Anichin (latest, ongoing, completed, season+episode sorting, non-`[ADS]` auto-selection, anti-popup sandbox)
- **Komik (Manhwa / Manga / Manhua):** Shinigami (`api.shinigami.io` — format flags, genre/status filter, full chapter pagination loop, vertical strip reader with jump dropdown & keyboard shortcuts, live public comments, optional token-based bookmark/history sync)
- **Film:** LK21 (`tv14.lk21official.cc` — direct pure-Rust scraper + `videonode.de/api.php` unwrapper, auto-prefers `CAST` & `HYDRAX`)
- **Drama Pendek / Dracin:** DramaBox (via lightweight local Node bridge on `:3095` — direct 720p MP4 + Download)

## Key Features
- Single-binary Rust server with gzip compression & in-memory TTL cache
- Zero-DB browser storage (`localStorage` history, bookmarks, watched markers, video resume timestamp, Export/Import JSON)
- Zero-DB analytics (`POST /api/track` via `sendBeacon`, `GET /api/analytics` persisted to `analytics.json`)
- Anti-popup iframe sandbox & image proxy (`/api/img`)
- Responsive desktop + native-style mobile bottom navigation & slide-in drawer
- Optional `window.MXA_API_BASE` for static frontend hosting

## Run Locally
```bash
cargo run --release
# http://localhost:3000
```

## Docker
```bash
docker build -t introvert .
docker run -d -p 3000:3000 -v $(pwd)/analytics.json:/app/analytics.json introvert
```
