<div align="center">
  <img src="public/spox-icon.png" alt="Spox Logo" width="84" height="84" />
  <h1>Spox</h1>
  <p>
    Ultra-hafif, düşük güç, düşük RAM ve CPU tüketimli açık kaynaklı <strong>Spotify masaüstü istemcisi</strong>.
  </p>
  <p>
    <a href="https://github.com/RipperXoX/Spox/releases/latest">
      <img src="https://img.shields.io/github/v/release/RipperXoX/Spox?style=flat-square&color=38d9e8&label=S%C3%BCr%C3%BCm" alt="Latest Release" />
    </a>
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/Lisans-MIT-2ec26b?style=flat-square" alt="MIT License" />
    </a>
    <img src="https://img.shields.io/badge/Tauri-v2-24C8DB?style=flat-square" alt="Tauri v2" />
    <img src="https://img.shields.io/badge/Rust-librespot%200.8-dea584?style=flat-square" alt="Rust" />
    <img src="https://img.shields.io/badge/Svelte-5-ff3e00?style=flat-square" alt="Svelte 5" />
  </p>
  <p>
    <a href="https://github.com/RipperXoX/Spox/releases/latest"><strong>Windows Kurulumunu İndir (.exe)</strong></a>
  </p>
</div>

---

## Ekran Görüntüleri

### Ana Sayfa & Zen Modu
![Spox Ana Sayfa](docs/screenshots/home.png)

### Spotify Profili & Aylık En Çok Dinlenenler
![Spox Profil](docs/screenshots/profile.png)

### Boyutlandırılabilir Mini Oynatıcı (Her Zaman Üstte)
<p align="center">
  <img src="docs/screenshots/mini-player.png" alt="Spox Mini Oynatıcı" width="420" />
</p>

---

## Öne Çıkan Özellikler

- **Ultra Düşük RAM & Güç Tüketimi:** Aktif kullanımda düşük bellek ayak izi; **Eco Tray Mode** (pencere kapatıldığında WebView'ı sonlandırma) ile arka planda müzik çalarken **~15–25 MB RAM** ve **<%0.5 CPU**. Ayarlar içindeki canlı RAM monitörü Windows Görev Yöneticisi ile birebir ölçüm sunar.
- **Bağımsız Yerel Ses Motoru (`librespot 0.8`):** Resmi Spotify uygulaması kapalıyken bile doğrudan çalar; **96 / 160 / 320 kbps** akış kalitesi ve **10-band Rust Ekolayzer (EQ)** destekler *(Spotify Premium gerektirir)*.
- **5 Ana Tema & Özel Vurgu Rengi:** **Koyu**, **Gece (AMOLED)**, **Okyanus**, **Orman** ve **Açık** temaları arasında katmanlı geçiş animasyonu + özel mat renk seçici ile tüm çubuk ve vurguları kişiselleştirme.
- **Yenilenen Boyutlandırılabilir Mini Oynatıcı:** Kenarlardan serbestçe büyütüp küçültme veya tek tıkla **Kompakt Çubuk**, **Orta Mod** ve **Albüm Kartı** görünümleri arasında geçiş, her zaman üstte sabitleme ve canlı beğeni senkronu.
- **Dahili OBS Yayın Widget'ı (Browser Source):** Eklentisiz, şeffaf arka planlı canlı şarkı kartı (`127.0.0.1:17492/obs`). **Modern Kart**, **Kompakt Şerit** ve **Minimal** stilleri, Spox vurgu rengi uyumu ve duraklatınca gizleme seçeneği.
- **4 Katmanlı Şarkı Sözü Motoru:** Büyük ekran senkronize şarkı sözleri, albüm rengine uyumlu arka plan ve Türkçe/nadir parçalarda yüksek kapsama oranı.
- **Masaüstü & Sosyal Entegrasyonlar:** Gerçek **"Spox dinliyor"** Discord Rich Presence, Windows SMTC medya kontrolleri, global kısayollar, dinleme etkinliği istatistikleri, podcast desteği ve otomatik uygulama güncellemesi.
- **Anlık Önbellek & Yumuşak Arayüz:** SQLite + 250 MB LRU HD kapak önbelleği, sekmeler arası anlık yükleme ve GPU hızlandırmalı yumuşak geçiş animasyonları (`%90–%140` arayüz ölçeklendirme).

---

## Klavye Kısayolları

| Kısayol | İşlev |
| :--- | :--- |
| `Space` | Oynat / Duraklat |
| `Ctrl + K` | Komut Paleti |
| `Ctrl + \` | Sağ Bölünmüş Paneli Aç / Kapat |
| `Ctrl + +` / `Ctrl + -` / `Ctrl + 0` | Arayüz Ölçeğini Büyüt / Küçült / Sıfırla |
| `Ctrl + Alt + M` | Mini Oynatıcıyı Aç / Kapat *(Global Kısayollar açıkken)* |

---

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
