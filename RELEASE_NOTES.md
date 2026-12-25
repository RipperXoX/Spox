## Spox v__VERSION__ — Daha Az Bellek

### İyileştirmeler
- **Arkada Çalarken Çok Daha Az RAM:** Başka bir pencereye geçtikten 20 saniye sonra Spox kullanmadığı belleği bırakır. Windows'taki ölçümümüzde Spox'un penceresi 145 MB yerine yaklaşık 50 MB tuttu. Geri dönünce yavaşlama olmaz. Uyumlu (Resmi DRM) motoru çalarken bu yapılmaz.
- **Gezilen Sayfalar Birikmiyor:** Bir sayfada kaldığında önceki sayfaların belleği hemen boşaltılır (yaklaşık 20 MB).
- **Küçük Kapaklar:** Kapaklar göründükleri boyutta indirilir. Listelerde kapak başına 88 KB yerine 3 KB iner.

### Düzeltmeler
- Söz sayfasında sağ panel açıkken şarkı adının kesilmesi azaltıldı.
- Yerel motorla çalarken "Albüme Git" düğmesi artık çalışıyor.

v0.2.0 ile gelen Soloist, macOS ve yeni kurulum için: [v0.2.0 notları](https://github.com/RipperXoX/Spox/releases/tag/v0.2.0)

### Windows Kurulumu
- **Önerilen:** `Spox___VERSION___x64-setup.exe` dosyasını indirip çalıştırın (yönetici izni gerektirmez).
- **Alternatif:** `Spox___VERSION___x64_en-US.msi`

### macOS Kurulumu (13.3 ve üzeri, Apple Silicon ve Intel)
- **Önerilen:** Terminal'e şunu yapıştırın: `curl -fsSL https://raw.githubusercontent.com/RipperXoX/Spox/main/scripts/install-macos.sh | bash`
- **Alternatif:** `Spox___VERSION___universal.dmg`. İlk açılışta **Sistem Ayarları > Gizlilik ve Güvenlik > Yine de Aç** adımı gerekir.
