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
    &nbsp;•&nbsp;
    <a href="#macos-kurulumu"><strong>macOS Kurulumu</strong></a>
  </p>
  <p><a href="README.md">English</a> • <strong>Türkçe</strong></p>
  <img src="docs/images/home.webp" alt="Spox ana sayfası, sağda arkadaşların dinledikleri" width="900" />
</div>

---

## Öne Çıkan Özellikler

- **Ultra Düşük RAM & Güç Tüketimi:** Aktif kullanımda düşük bellek ayak izi; **Eco Tray Mode** (pencere kapatıldığında WebView'ı sonlandırma) ile arka planda müzik çalarken **~15–25 MB RAM** ve **<%0.5 CPU**. Ayarlar içindeki canlı RAM monitörü Windows Görev Yöneticisi ile birebir ölçüm sunar.
- **Bağımsız Yerel Ses Motoru (`librespot 0.8`):** Resmi Spotify uygulaması kapalıyken bile doğrudan çalar; **96 / 160 / 320 kbps** akış kalitesi ve **10-band Rust Ekolayzer (EQ)** destekler *(Spotify Premium gerektirir)*.
- **Sana Ait Düzen:** Sırayı, arkadaşları, çalan parçayı, kenar çubuğunu ve oynatıcıyı istediğin yere taşı ya da serbest pencerede aç. Her parçanın ve sayfanın birkaç görünümü ve beş hazır düzen var.
- **14 Tema & Özel Renkler:** Koyu temalar (**Koyu, Gece, Grafit, Okyanus, Kutup, Orman, Mor Gece, Şarap, Kahve, Cam**) ve açık temalar (**Açık, Krem, Lavanta**), duvar kâğıdını (Wallpaper Engine dahil) geçiren **Masaüstü** teması *(Windows)*, kendi renginden kurulan **Özel** tema ve özel vurgu rengi.
- **Yenilenen Boyutlandırılabilir Mini Oynatıcı:** Kenarlardan serbestçe büyütüp küçültme veya tek tıkla **Kompakt Çubuk**, **Orta Mod** ve **Albüm Kartı** görünümleri arasında geçiş, her zaman üstte sabitleme ve canlı beğeni senkronu.
- **Dahili OBS Yayın Widget'ı (Browser Source):** Eklentisiz, şeffaf arka planlı canlı şarkı kartı. 5 düzen (**Kart, Şerit, Dikey, Plak, Sözler**), 8 tema, renk, boyut, köşe ve gösterilecek bilgi seçenekleri; hepsi ayarlarda canlı önizlemeyle. Değişiklikler OBS'e kendiliğinden yansır.
- **Spotify Mixleri, Arkadaşlar & Yenilikler:** Hesabına özel mixler, takip ettiğin kişilerin dinledikleri ve sanatçılarının yeni çıkanları. Spotify bağlantısı yapıştırarak ekleme ve kişi arama.
- **4 Katmanlı Şarkı Sözü Motoru:** Büyük ekran senkronize şarkı sözleri, albüm rengine uyumlu arka plan ve Türkçe/nadir parçalarda yüksek kapsama oranı.
- **Masaüstü & Sosyal Entegrasyonlar:** Gerçek **"Spox dinliyor"** Discord Rich Presence, Windows SMTC medya kontrolleri, global kısayollar, dinleme etkinliği istatistikleri, podcast desteği ve otomatik uygulama güncellemesi.
- **Spox Özeti & Akıllı Listeler:** Haftalık, aylık ve yıllık dinleme özeti, paylaşılacak kart ve dinleme geçmişine göre kendini güncelleyen listeler.
- **Liste Araçları:** Toplu seçim ve sıralama, klasörler, otomatik liste yedeği, tekrar eden ve çalınamayan şarkıları temizleme.
- **Sana Ait Düzen:** Sıra, Arkadaşlar, Çalan Parça ve Sözler birbirinin yanına, altına ya da serbest bir pencereye sürüklenir; oynatıcı üstte, altta ya da yanlarda durabilir.
- **Yayıncılar İçin:** Twitch sohbetinden ve Kick sadakat puanıyla şarkı isteği, OBS kartında canlı sözler.
- **Birlikte Dinleme:** **Jam** başlatma ve katılma (QR kod, bağlantı ya da Discord üzerinden), **Blend** ortak listeleri ve bir arkadaşının dinlediği şarkılara **Eşlik et**. **Gizli oturumda** çaldıkların arkadaşlarına ve Discord'a gösterilmez.
- **13 dilde arayüz (bilgisayarının dilini kendiliğinden seçer), Last.fm, oyun modu ve terminal komutu** (`spox next`, `spox volume 40`).
- **Anlık Önbellek & Yumuşak Arayüz:** SQLite + 250 MB LRU HD kapak önbelleği, sekmeler arası anlık yükleme ve GPU hızlandırmalı yumuşak geçiş animasyonları (`%90–%140` arayüz ölçeklendirme).

---

## macOS Kurulumu

macOS 13.3 veya üzeri gerekir. Aynı paket hem Apple Silicon (M1 ve sonrası) hem Intel Mac'lerde çalışır.

### Tek komutla (önerilen)

**Terminal** uygulamasını aç, şu satırı yapıştır ve Enter'a bas:

```bash
curl -fsSL https://raw.githubusercontent.com/RipperXoX/Spox/main/scripts/install-macos.sh | bash
```

Komut son sürümü indirir, dosyanın SHA-256 özetini sürümdeki listeyle karşılaştırır ve Spox'u Uygulamalar klasörüne koyar. Güncellemek için aynı komutu yeniden çalıştırabilirsin. Ne yaptığını önce görmek istersen: [`scripts/install-macos.sh`](scripts/install-macos.sh).

### `.dmg` ile

1. [Son sürümden](https://github.com/RipperXoX/Spox/releases/latest) `universal.dmg` ile biten dosyayı indir, aç ve Spox'u Uygulamalar klasörüne sürükle.
2. Spox'u bir kez aç. macOS geliştiriciyi doğrulayamadığını söyleyip uygulamayı engeller, pencereyi kapat.
3. Elma menüsü > **Sistem Ayarları** > **Gizlilik ve Güvenlik** bölümüne gir ve aşağıdaki **Güvenlik** başlığına in.
4. Spox'un yanındaki **Yine de Aç** düğmesine bas, Mac parolanı gir ve onayla. Düğme, uygulamayı açmayı denedikten sonra yaklaşık bir saat görünür.

Bu adım yalnızca ilk açılışta gerekir. Apple'ın kendi anlatımı: [Mac'inizde uygulamaları güvenle açma](https://support.apple.com/tr-tr/102445).

### Bilmen gerekenler

- Spox, Apple'ın ücretli geliştirici sertifikasıyla imzalı değildir. Terminal komutuyla kurulumda macOS bu uyarıyı göstermez; bu yüzden komutu yalnızca bu sayfadan kopyala.
- Bir güncellemeden sonra macOS, Spox'un Anahtar Zinciri'ndeki oturum bilgisine erişmesi için parolanı sorabilir. **Her Zaman İzin Ver**'i seç.
- **Uyumlu (Resmi DRM)** ses modu macOS'ta yoktur. Müzik yerel motorla, Apple Silicon Mac'lerde istersen **Soloist** ile de çalar.

---

## Klavye Kısayolları

Mac'te `Ctrl` yerine `⌘` kullanılır (global kısayollar hariç). Tam ekran oynatıcı Windows'ta `F11`, Mac'te `⌘ + Shift + F` ile açılır.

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

Spox, librespot 0.8.0'ı birkaç küçük değişiklikle (`src-tauri/librespot.patch`) kullanır. `pnpm tauri` bunu kendisi hazırlar; doğrudan `cargo` çalıştıracaksan önce bir kez `node scripts/librespot.mjs` de.

### Kontroller
```bash
pnpm check        # Svelte + TypeScript tip kontrolü
pnpm build        # Üretim ön yüz derlemesi
```

## Katkı

Hata bildirimi, fikir ve çeviri düzeltmesi için [bir konu aç](https://github.com/RipperXoX/Spox/issues/new/choose). Kod göndermek istersen: [CONTRIBUTING.md](CONTRIBUTING.md) (İngilizce).

## Lisans

[MIT](LICENSE). Spox bağımsız bir projedir, Spotify ile bağlantısı yoktur ve Spotify tarafından onaylanmamıştır.
