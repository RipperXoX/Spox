# Spox

Ultra-hafif, düşük güç, düşük RAM ve CPU tüketimli açık kaynaklı **Spotify masaüstü istemcisi**.

**Tauri v2**, **Rust (`librespot`)**, **Svelte 5** ve **Tailwind CSS** ile modern çoklu sekme, Split-View ve özelleştirilebilir yerleşim deneyimi sunmak için tasarlanmıştır.

## Hedefler & Özellikler

- **Ultra Düşük Kaynak Tüketimi:** Aktif kullanımda ~50–90 MB RAM; **Eco Tray Mode** (sistem tepsisinde WebView kapatma) ile arka planda müzik çalarken **~15–25 MB RAM** ve **<%0.5 CPU**.
- **Bağımsız Yerel Oynatıcı + Spotify Connect:** `librespot` motoru sayesinde resmi Spotify uygulaması kapalıyken bile doğrudan çalma (Spotify Premium gerektirir).
- **Dinamik Çoklu Sekme & Split-View:** Çalma listelerini, albümleri, sanatçıları ayrı sekmelerde açma, sık kullanılanları sabitleme ve yan yana bölünmüş ekran.
- **Modern Yerleşim Profilleri:** Klasik, Kompakt, Odak/Zen profilleri, taşınabilir oynatıcı çubuğu, Mini Player (Always-on-top) ve `Ctrl+K` Komut Paleti.
- **Güç & Masaüstü Entegrasyonu:** Otomatik Pil/Eco Modu, Windows Medya Kontrolleri (SMTC), global kısayollar, SQLite + LRU kapak önbelleği.
- **Gelişmiş Dinleme:** Senkronize şarkı sözleri (LRCLIB), Rust 10-band Ekolayzer (EQ) & normalizasyon, Discord Rich Presence, Podcast desteği.

## Geliştirme Ortamı

### Gereksinimler
- [Node.js](https://nodejs.org/) (v20+) ve [pnpm](https://pnpm.io/)
- [Rust](https://rustup.rs/) (stable toolchain) + Windows'ta Visual Studio C++ Build Tools & WebView2

### Çalıştırma
```bash
pnpm install
pnpm dev          # Yalnızca Svelte 5 arayüz önizlemesi
pnpm tauri dev    # Tam Tauri v2 masaüstü uygulaması
```

### Kontroller
```bash
pnpm check        # Svelte + TypeScript tip kontrolü
pnpm build        # Üretim ön yüz derlemesi
```

## Lisans

[MIT](LICENSE)
