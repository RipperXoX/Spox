## Spox v__VERSION__ — Girişte Kapanma Düzeltmesi

### Yenilikler
- **0.4.1 ile Gelenler:** Güncellemeyi atladıysan bunlar da bu sürümde: Beğenilenlerde tür filtresi, istemediğin şarkı ve sanatçıları engelleme, müzikle uyanma, söz kartı, Blend hikâyesi ve klasörü, tanıtım turu.

### Düzeltmeler
- **Girişte Kapanma:** Premium olmayan bir Spotify hesabıyla giriş yapınca Spox hiçbir şey söylemeden kapanıyor, sonraki açılışlarda da aynı şey oluyordu. Artık açık kalır, giriş ekranında nedenini yazar ve başka bir hesapla girmene izin verir. Spox'ta müzik çalmak için Spotify Premium gerekir.
- **Premium Bitince:** Aboneliğin Spox açıkken biterse program kapanmaz, giriş ekranında bunu söyler.
- **Eşlik Ederken Başka Şarkı:** Bir arkadaşına eşlik ederken şarkı sende tam bittiği anda onun sıradaki şarkısı yerine benzer bir şarkı çalabiliyor, sonra eşlik kendiliğinden bitiyordu. Artık her zaman arkadaşının şarkısı çalar.

### Windows Kurulumu
- **Önerilen:** `Spox___VERSION___x64-setup.exe` dosyasını indirip çalıştırın (yönetici izni gerektirmez).
- **Alternatif:** `Spox___VERSION___x64_en-US.msi`

### macOS Kurulumu (13.3 ve üzeri, Apple Silicon ve Intel)
- **Önerilen:** Terminal'e şunu yapıştırın: `curl -fsSL https://raw.githubusercontent.com/RipperXoX/Spox/main/scripts/install-macos.sh | bash`
- **Alternatif:** `Spox___VERSION___universal.dmg`. İlk açılışta **Sistem Ayarları > Gizlilik ve Güvenlik > Yine de Aç** adımı gerekir.
