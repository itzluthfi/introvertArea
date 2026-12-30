<div align="center">
  <img src="docs/media/logo-cat.svg" alt="Introvert Area Logo" width="84" height="84" />
  <h1>Introvert Area</h1>
  <p>Satu aplikasi ringan tanpa iklan untuk streaming &amp; membaca lintas <strong>7 kategori · 9 sumber</strong>.<br/>Windows Desktop (Tauri) · Android APK (Flutter WebView) · Single-binary Rust (<code>axum</code>).</p>
  <p>
    <a href="https://itzluthfi.github.io/introvertArea/"><strong>Landing Page</strong></a> ·
    <a href="https://github.com/itzluthfi/introvertArea/releases/latest"><strong>Releases</strong></a> ·
    <a href="https://github.com/itzluthfi/introvertArea/releases/latest/download/Introvert_2.3.0_x64-setup.exe">Windows Setup</a> ·
    <a href="https://github.com/itzluthfi/introvertArea/releases/latest/download/introvert-android-v2.3.0.apk">Android APK</a>
  </p>
  <p>
    <img src="https://img.shields.io/badge/Anime-Otakudesu%20%C2%B7%20Samehadaku-18181b?style=flat-square&labelColor=09090b&color=27272a" alt="Anime" />
    <img src="https://img.shields.io/badge/Donghua-Anichin-18181b?style=flat-square&labelColor=09090b&color=27272a" alt="Donghua" />
    <img src="https://img.shields.io/badge/Komik-Shinigami-18181b?style=flat-square&labelColor=09090b&color=27272a" alt="Komik" />
    <img src="https://img.shields.io/badge/Novel-NovelRingan-18181b?style=flat-square&labelColor=09090b&color=27272a" alt="Novel" />
    <img src="https://img.shields.io/badge/Film-LK21-18181b?style=flat-square&labelColor=09090b&color=27272a" alt="Film" />
    <img src="https://img.shields.io/badge/Series-NontonDrama-18181b?style=flat-square&labelColor=09090b&color=27272a" alt="Series" />
    <img src="https://img.shields.io/badge/Drama-DramaBox%20%C2%B7%20Dailymotion-18181b?style=flat-square&labelColor=09090b&color=27272a" alt="Drama" />
  </p>
</div>

---

## Sumber Aktif

| Kategori | Sumber | Format / Catatan |
| --- | --- | --- |
| **Anime** | Otakudesu, Samehadaku | Ongoing, completed, movies, jadwal rilis, filter genre, server/quality switcher, direct MP4 |
| **Donghua** | Anichin | Latest, ongoing, completed, auto-pilih server non-`[ADS]`, penanda tonton |
| **Komik** | Shinigami (`api.shinigami.io`) | Manhwa / Manga / Manhua + badge bendera, search & sort chapter, auto-scroll reader, komentar live |
| **Novel** | NovelRingan (`novelringan.com`) | 6,700+ LN/WN Bahasa Indonesia, daftar chapter penuh JSON, reader in-app (Dark/Sepia/OLED, A-/A+, Serif/Sans) |
| **Film** | LK21 (`tv14.lk21official.cc`) | Scrape native + filter Genre/Country/Year, search JSON upstream, komentar asli Artalk |
| **Series** | NontonDrama (`tv1.nontondrama.vip`) | Tab terpisah, multi-season/episode, filter Genre/Country/Year |
| **Drama** | DramaBox & Dailymotion | DramaBox native direct 720p MP4 (tanpa Node bridge) + Dailymotion full-duration drama Sub Indo via proxy HLS in-app |

*(Catatan: Playback Melolo belum disertakan karena endpoint upstream diblokir `shark risk control` / `code: 300001`.)*

## Fitur Utama
- **Tanpa iklan & direct IP perangkat sendiri** — server tertanam di binary Rust / Tauri (Windows) dan proxy Dart lokal (Android).
- **UI 1:1 lintas platform** — desktop, web, dan Android APK memakai antarmuka `static/index.html` yang sama.
- **Pencarian global & per kategori** — satu kolom cari lintas semua sumber, plus search bar khusus di tiap halaman kategori.
- **Reader & Player in-app** — HLS proxy Dailymotion bebas redirect, kontrol kecepatan, auto-resume, auto-scroll komik, dan reader novel bebas distraksi.
- **Penyimpanan lokal tanpa database** — history, bookmark, marker episode/chapter selesai, dan ekspor/impor JSON di `localStorage`.
- **Personalisasi modular:** 5 tema (`Obsidian`, `AMOLED`, `Midnight`, `Warm Espresso`, `Moss`), suasana/cuaca ringan (`Hujan Malam`, `Kunang-kunang`, `Auto Jam`, `Cuaca Live Open-Meteo`), mikro-animasi *specular border*, dan **Custom Cat Pet Engine** (4 varian bulu, 10 state fisika spring).
- **Windows Interactive Notch & System Tray:** floating pill tepi layar (Kanan/Atas/Kiri, auto-collapse/expand, 1-klik lanjut tonton/baca) + notifikasi update bookmark (in-app inbox, Cat Peek, & Windows Native Toast opsional).
- **Analitik lokal opsional** — `POST /api/track` & `GET /api/analytics` tersimpan ke `analytics.json`.

## Preview

| Beranda | Anime |
| :---: | :---: |
| ![Beranda](docs/screenshots/01-home.webp) | ![Anime](docs/screenshots/02-anime.webp) |

| Donghua | Komik |
| :---: | :---: |
| ![Donghua](docs/screenshots/08-donghua.webp) | ![Komik](docs/screenshots/03-komik.webp) |

| Film (LK21) | Series (NontonDrama) |
| :---: | :---: |
| ![Film LK21](docs/screenshots/04-film-lk21.webp) | ![Series NontonDrama](docs/screenshots/09-series-nd.webp) |

| Drama (DramaBox & Dailymotion) | Detail Komik & Komentar |
| :---: | :---: |
| ![Drama](docs/screenshots/05-drama-dramabox.webp) | ![Detail Komik](docs/screenshots/06-komik-detail.webp) |

| Komentar Asli LK21 | Novel &amp; Reader (NovelRingan) |
| :---: | :---: |
| ![Komentar LK21](docs/screenshots/07-lk21-comments.webp) | ![Novel Reader](docs/screenshots/11-novel-reader.webp) |

### Mobile (Android APK)

<p align="center">
  <img src="docs/screenshots/mobile-v2-home.webp" width="18%" alt="Mobile Home" />
  <img src="docs/screenshots/mobile-anime.webp" width="18%" alt="Mobile Anime" />
  <img src="docs/screenshots/mobile-komik.webp" width="18%" alt="Mobile Komik" />
  <img src="docs/screenshots/mobile-film.webp" width="18%" alt="Mobile Film" />
  <img src="docs/screenshots/mobile-series.webp" width="18%" alt="Mobile Series" />
</p>

## Unduh & Jalankan

- **Windows (Tauri):** Unduh `Setup.exe`, `.msi`, atau `portable GUI` di [Releases](https://github.com/itzluthfi/introvertArea/releases/latest).
- **Android:** Unduh APK universal di [Releases](https://github.com/itzluthfi/introvertArea/releases/latest).
- **Self-Host (Rust):**
  ```bash
  git clone https://github.com/itzluthfi/introvertArea.git
  cd introvertArea
  cargo run --release
  # http://localhost:3000
  ```
- **Docker:**
  ```bash
  docker build -t introvert .
  docker run -d -p 3000:3000 -v $(pwd)/analytics.json:/app/analytics.json introvert
  ```
