## Spox v__VERSION__ — Daha Sağlam Bağlantı ve Doğru Dinleme Geçmişi

### Düzeltmeler
- **Yerel Motor:** Motor 10 saniye boyunca yanıt vermezse Spox bağlantıyı kendisi yeniler ve seçtiğin şarkıyı yeniden yükler. Spox'u kapatıp açman gerekmez.
- **Kopan Bağlantı:** Bağlantı şarkı yüklenirken koparsa Spox şarkıyı unutmaz, birkaç saniyede yeniden bağlanıp kaldığı yerden çalar.
- **Açılıştan Sonra:** Çalmayan şarkıda ileri geri sarmak artık "Aktif cihaz bulunamadı" uyarısı vermez. İlk şarkıda ses kendiliğinden %70'e çıkmaz.
- **Dinleme Özeti:** Seçtiğin dönemin tamamından hesaplanır. Önceden yalnızca son 150 şarkıya bakıyordu.
- **Dinleme Süresi:** Gerçekten dinlediğin süre sayılır. Hemen geçtiğin şarkılar dinlenmiş sayılmaz. Ortak şarkılar bütün sanatçılarına yazılır.
- **Bütün Motorlar:** Soloist ve Uyumlu motorla dinlediklerin de geçmişe girer.
- **Yumuşak Geçiş:** Yerel motorda pencere kapalıyken de çalışır ve ses çubuğunu oynatmaz.
- **Söz Arka Planı:** Söz ekranı ve tam ekran artık her temada siyah kalmaz, temanın ve kapağın rengini alır.
- **Açık Temalar:** Silik kalan yazılar ve düğmeler okunur hâle geldi.
- **Kişi Arama:** Üst çubukta arayıp Enter'a basınca kişiler de aranır. Aradığın ad birine aitse o profil en üstte çıkar.
- **Anahtarlar:** Vurgu rengi beyaz ya da çok açıkken açık anahtarların topuzu artık kaybolmaz.

### Yenilikler
- **Yeni Dinleme Etkinliği:** Sayfa baştan tasarlandı. Son 7 ya da 30 günde ne kadar dinlediğini, günlere göre grafiği, en çok dinlediğin şarkı ve sanatçıları gösterir.
- **Yeni Tam Ekran:** Sözler ekranı doldurur, kapağı gizleyince daha da büyür. Dört arka plandan birini seçebilirsin: Bulanık kapak, Akan renkler, Kapak rengi, Sade (B tuşu).
- **Arkadaşlar Paneli:** Şimdi dinleyenler kapağın renginde büyük kartlarda, diğerleri altta sade satırlarda görünür.
- **İndirilenler:** Sınır 10, 20 ya da 50 GB seçilebilir.
- **Cam Teması:** Kapağın rengi arkadan süzülür, paneller hafifçe saydamdır. Ayarlar > Görünüm'den seçebilirsin.
- **Geçmiş Artık Silinmiyor:** Önceden 500 şarkıdan eskisi siliniyordu. Geçmiş yalnızca bilgisayarında durur, Dinleme Etkinliği sayfasından silebilirsin.
- **Hata Kayıtları:** Son iki açılışın kaydı bilgisayarında saklanır, böylece yeniden başlatınca kaybolmaz.

### Windows Kurulumu
- **Önerilen:** `Spox___VERSION___x64-setup.exe` dosyasını indirip çalıştırın (yönetici izni gerektirmez).
- **Alternatif:** `Spox___VERSION___x64_en-US.msi`

### macOS Kurulumu (13.3 ve üzeri, Apple Silicon ve Intel)
- **Önerilen:** Terminal'e şunu yapıştırın: `curl -fsSL https://raw.githubusercontent.com/RipperXoX/Spox/main/scripts/install-macos.sh | bash`
- **Alternatif:** `Spox___VERSION___universal.dmg`. İlk açılışta **Sistem Ayarları > Gizlilik ve Güvenlik > Yine de Aç** adımı gerekir.
