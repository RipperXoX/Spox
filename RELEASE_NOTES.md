## Spox v__VERSION__ — Tek Tıkla OBS, Çalan Listeler ve Müzikle Akan Dalgalar

### Yenilikler
- **Yayın Ayarları:** OBS için ayrı ve daha sade bir sayfa: daha çok ayar, adım adım kurulum anlatımı.
- **Kartı OBS'e Tek Tıkla Ekle:** OBS açıkken Spox kartı sahnene kendisi ekler, boyutunu da ayarlar. OBS'te WebSocket sunucusunun açık olması gerekir, sayfada nasıl açılacağı yazıyor.
- **Sözü Olmayan Şarkılarda Dalgalar:** Sözler sayfasında ve tam ekranda kapak renginde dalgalar akar. Sakin şarkıda yavaş, hareketli şarkıda daha canlıdır. İstersen kapatabilirsin.
- **Çalan Liste Belli:** Çalan çalma listesi kenar çubuğunda, ana sayfada ve kitaplıkta işaretli. Çalan şarkının yanında oynat simgesi yerine hareket eden çubuklar var.
- **Bir Şarkıyı Birkaç Kez Çal:** Şarkıya sağ tıkla, kaç kez çalacağını seç. Sonra sıradaki şarkıyla devam eder.
- **Liste Sayfası:** Çalma listesinin üstünde kendi kapaklarından ve renginden bir arka plan var.
- **Pencere Adında Şarkı:** Görev çubuğundaki önizlemede çalan şarkının adı yazar.
- **Söz Kaydırma Hatırlanır:** Sözler şarkıya uymuyorsa yaptığın kaydırma o şarkı için saklanır, tam ekranda da geçerlidir.

### İyileştirmeler
- **Şarkı Seçme:** Yan yana seçilen şarkılar tek blok olur, alttaki çubukta şarkı sayısı ve toplam süre yazar.
- **Taşıma Uyarısı:** Sana ait olmayan bir listede şarkı taşımaya çalışınca Spox nedenini söyler. Liste sıralıyken ya da liste içinde arama yaparken de ne yapman gerektiğini yazar.
- **Dar Pencere:** Şarkı listesi dar kalınca kapaklar ezilmez, şarkı adları kaybolmaz.

### Düzeltmeler
- **Takip Bildirimi:** Yeni takip eden biri bazen hiç bildirilmiyordu. Bu düzeltildi, takipçilere artık daha sık bakılıyor.
- **OBS Kartı:** %150 boyutu çalışmıyordu, sözlerin gölgesi bozuk görünüyordu ve hazır görünümler seçtiğin düzeni değiştiriyordu.
- **Söz Kaydırma:** Yaptığın kaydırma sonraki şarkıya da taşınıyordu.

### Windows Kurulumu
- **Önerilen:** `Spox___VERSION___x64-setup.exe` dosyasını indirip çalıştırın (yönetici izni gerektirmez).
- **Alternatif:** `Spox___VERSION___x64_en-US.msi`

### macOS Kurulumu (13.3 ve üzeri, Apple Silicon ve Intel)
- **Önerilen:** Terminal'e şunu yapıştırın: `curl -fsSL https://raw.githubusercontent.com/RipperXoX/Spox/main/scripts/install-macos.sh | bash`
- **Alternatif:** `Spox___VERSION___universal.dmg`. İlk açılışta **Sistem Ayarları > Gizlilik ve Güvenlik > Yine de Aç** adımı gerekir.
