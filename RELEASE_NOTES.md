## Spox v__VERSION__ — F11 Tam Ekran Optimizasyonu, Gelişmiş Eco Modu ve Arama İyileştirmeleri

### Yeni Özellikler
- **F11 Tam Ekran Oynatıcı & Ultra Optimizasyon:** F11 açıkken arka plan arayüzü tamamen askıya alınır (sıfır gereksiz çizim/GPU yükü), şarkı sözleri `content-visibility` + ikili arama ile çalışır, 3.2 sn hareketsizlikte üst bar gizlenir; boş alanlardan pencere serbestçe sürüklenebilir, `L` ile sözler açılıp kapatılabilir ve `←`/`→` ile ±5 sn sarılabilir.
- **Otomatik Periyodik Bellek Temizliği:** İnaktif çalma listesi/arama JS önbellekleri, SQLite `PRAGMA shrink_memory` ve Windows `K32EmptyWorkingSet` temizliği varsayılan olarak 5 dakikada bir sessizce çalışır (Ayarlar > Canlı Kaynak & Güç Monitörü'nden `Kapalı / 3 / 5 / 10 / 15 dk` seçilebilir).
- **Geliştirilmiş Eco Modu:** `<html>` düzeyinde GPU maskeleri, filtreler ve metin gölgeleri kapatılır, ortam renk katmanı anında boşaltılır ve yoklama aralığı 45 saniyeye düşürülür.
- **Çevrimdışı Yerel Müzik Dosyaları & Ses Çıkış Seçici:** Ses çıkış cihazı seçimi, yumuşak crossfade, podcast ±15 sn sarma ve %100 çevrimdışı yerel müzik çalma desteği.
- **Tek Tık Radyo, Günlük Mixler ve Kitaplık Yenilikleri:** Parça/Sanatçı radyosu, Ana Sayfa Günlük Mixler, Yeni Çıkanlar rafı, liste sabitleme/sıralama, sürükle-bırak parça sıralama ve Kayıtlı Albümler sekmesi.

### Arama & Kararlılık İyileştirmeleri
- **Sanatçı ve Çalma Listesi Öncelikli Arama:** Hem üst hızlı aramada hem tam arama sayfasında **Sanatçılar** ve **Çalma Listeleri** önceliklendirildi; **Profiller** yalnızca `open.spotify.com/user/...` veya `spotify:user:...` profil bağlantısı yapıştırıldığında görünür.
- **Otomatik Yeniden Bağlanma:** Beklenmeyen bağlantı kopmalarında yerel ses motoru otomatik olarak yeniden bağlanır.

### Windows Kurulumu
- **Önerilen:** `Spox___VERSION___x64-setup.exe` dosyasını indirip çalıştırın (yönetici izni gerektirmez).
- **Alternatif:** `Spox___VERSION___x64_en-US.msi`
