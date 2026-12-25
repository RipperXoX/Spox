## Spox v__VERSION__ — Soloist, macOS ve Yeni Kurulum

### Yeni Özellikler
- **Soloist Ses Motoru:** Spotify'ın kendi küçük oynatıcısı artık Spox'un içinden kullanılabiliyor. Ayarlar'daki **İndir ve kur** düğmesi onu doğrudan Spotify'dan indirir, rehber gerisini adım adım gösterir. Spotify Premium ve sana ait bir API anahtarı gerekir.
- **İlk macOS Sürümü:** Spox artık Apple Silicon ve Intel Mac'lerde de kurulabiliyor. Bu ilk sürüm olduğu için bir sorun görürsen bize yaz. Soloist yalnızca Apple Silicon Mac'lerde çalışır, Uyumlu (Resmi DRM) motoru macOS'ta yoktur.
- **Yeni Windows Kurulumu:** Kurulum, güncelleme ve kaldırma tek sayfalık, koyu ve sade bir pencerede.
- **İndirmeyi Durdurma:** Süren indirmeyi istediğin an durdurabilirsin. Zaten indirilmiş şarkılar yeniden indirilmez, dosyası eksik olanlar işaretlenir.
- **Adım Adım Client ID Rehberi:** Uyumlu (Resmi DRM) motorunu bağlamak için gereken adımlar uygulamanın içinde.

### İyileştirmeler
- **Kopan Bağlantı Kendini Onarıyor:** İnternet kesilince veya bilgisayar uykudan uyanınca Spox yeniden bağlanır ve şarkı kaldığı yerden sürer.
- **Daha Az Bellek:** Pencereyi küçültünce bellek boşaltılır. DRM motorundan çıkınca belleği geri verilir.
- **Arama Sırası:** Önce şarkılar, sonra çalma listeleri gösterilir.
- **Çevrimdışı Adlar:** İnternet yokken profil adları kimlik numarasına dönüşmez.
- **Eco Modu:** Pilde kendiliğinden açılır, şarjda kapanır ve kendi ayarlarını değiştirmez.

### Düzeltmeler
- Yumuşak geçişten sonra sesin kısık kalması düzeltildi.
- Yumuşak geçiş artık Spotify'a gereksiz istek göndermiyor.
- Pencere tepsideyken medya tuşları doğru çalışıyor.
- İndirilenler sayfasındaki kesik kutular ve taşan menüler düzeltildi.
- Kaldırırken "verileri sil" seçeneği artık indirilen şarkıları ve önbelleği de siliyor.

### Windows Kurulumu
- **Önerilen:** `Spox___VERSION___x64-setup.exe` dosyasını indirip çalıştırın (yönetici izni gerektirmez).
- **Alternatif:** `Spox___VERSION___x64_en-US.msi`

### macOS Kurulumu (13.3 ve üzeri, Apple Silicon ve Intel)
- **Önerilen:** Terminal'e şunu yapıştırın: `curl -fsSL https://raw.githubusercontent.com/RipperXoX/Spox/main/scripts/install-macos.sh | bash`
- **Alternatif:** `Spox___VERSION___universal.dmg`. İlk açılışta **Sistem Ayarları > Gizlilik ve Güvenlik > Yine de Aç** adımı gerekir.
