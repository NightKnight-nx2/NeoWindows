# NeoWindows

[English](README.md) · **Türkçe**

Windows 11'i daha sakin, daha hızlı kullanılır ve daha anlaşılır yapan bir panel ve kurulum betikleri. Panel, [PixelPerch](https://github.com/Rover1218/PixelPerch) (MIT) projesinin çatallanmış hâlidir: ekranın üstünde bir ada ve isteğe bağlı olarak görev çubuğunun yerine geçen bir dock.

## Ekran görüntüleri

<table>
<tr><td align="center"><img src="docs/ring.png" width="260" alt="Ctrl + sürükle: halka"><br>Ctrl + sürükle: halka</td><td align="center"><img src="docs/ring-more.png" width="260" alt="Fare tekerleği: ikinci halka"><br>Fare tekerleği: ikinci halka</td><td align="center"><img src="docs/ring-pdf.png" width="260" alt="PDF işlemleri"><br>PDF işlemleri</td></tr>
</table>

<p align="center"><img src="docs/drop.png" width="500" alt="Adaya dosya bırakma: rafta tut, dönüştür ya da kimin kilitlediğine bak"><br>Adaya dosya bırakma: rafta tut, dönüştür ya da kimin kilitlediğine bak</p>

<table>
<tr><td align="center"><img src="docs/media.png" width="400" alt="Ada: medya"><br>Ada: medya</td><td align="center"><img src="docs/gauges.png" width="400" alt="Göstergeler"><br>Göstergeler</td></tr>
<tr><td align="center"><img src="docs/health.png" width="400" alt="Sağlık"><br>Sağlık</td><td align="center"><img src="docs/tools.png" width="400" alt="Ekran görüntüsü ve dönüştürme"><br>Ekran görüntüsü ve dönüştürme</td></tr>
<tr><td align="center"><img src="docs/calendar.png" width="400" alt="Takvim"><br>Takvim</td><td align="center"><img src="docs/processes.png" width="400" alt="İşlemler"><br>İşlemler</td></tr>
</table>

<p align="center"><img src="docs/dock.png" width="600" alt="Dock"><br>Dock</p>

## NeoWindows'un PixelPerch'e ekledikleri

- **Göstergeler** sekmesi: işlemci, RAM, seçilebilir ekran kartı, sıcaklık, disk, ağ
- **Sağlık** sekmesi: pil yıpranması, SSD sağlık kaydı, bellek testi kaydı
- **Güç profilleri**: şarjdayken Performans, pildeyken Tasarruf; elle de seçilebilir (`data\profiles.toml`)
- **Ctrl basılıyken dosya sürükle**: işlem halkası açılır. Resim dönüştürme (WEBP, GIF, ICO, HEIC dahil), PDF birleştirme, bölme ve sıkıştırma, ZIP / 7z / RAR oluşturma ve açma, video ve ses sıkıştırma
- **Bu dosyayı kim kilitliyor?** adadan ve sağ tık menüsünden
- [Everything](https://www.voidtools.com) ile **dosya arama** (Alt+Space), sonuçlarda Windows'un sağ tık menüsü
- **Bildirimler** adada; WhatsApp için "sohbete git" ve "yanıtla"
- [NeoCyber](https://github.com/NightKnight-nx2/neocyber) (Zapret) için **NeoCyber** sekmesi

## Gerekenler

- Windows 11, x64. Yalnızca tek bir dizüstünde denendi (Intel + NVIDIA).
- Yönetici olan bir kullanıcı hesabı
- Everything'i kurulum yüklesin istiyorsan `winget`
- İsteğe bağlı: WinRAR (RAR oluşturmak için), Windows'un HEIF eklentileri (HEIC için)

## Kurulum

### Hazır sürümden

1. **Releases** bölümünden `NeoWindows-win-x64.zip` dosyasını indir.
2. Zip'e sağ tıkla → Özellikler → **Engellemeyi kaldır**, sonra klasöre çıkar.
3. `kur.bat` dosyasını çalıştır.

Program dijital olarak imzalı değil, bu yüzden Windows SmartScreen uyarabilir. Sürüm sayfasındaki SHA-256 değerini karşılaştır ya da kendin derle.

### Kaynaktan

"C++ ile masaüstü geliştirme" bileşenli Visual Studio ve [Rust](https://rustup.rs) gerekir. Önce `derle.bat`, sonra `kur.bat`.

## Kurulum neler yapar

Her adım önce sorar. Enter'a basmak **hayır** demektir. Yapılan değişiklikler geri alınabilmesi için kaydedilir.

| Adım | Ne olur |
|---|---|
| Geri yükleme noktası | İsteğe bağlı, her şeyden önce |
| Panel | `%LOCALAPPDATA%\Programs\NeoWindows` klasörüne kopyalanır |
| Dock, tema | Seçim senin. Duvar kâğıdına dokunulmaz |
| Açılışta başlatma | Normal yetkili bir zamanlanmış görev |
| Everything | Yoksa kurulur; sonra sessiz başlayacak, sistem tepsisinde simgesi olmayacak ve güncelleme sormayacak şekilde ayarlanır |
| Panelin tepsi simgesi | İstersen gizlenir; Ayarlar ve Çıkış için adaya sağ tıklanır |
| Açılış programları | Tek tek sorulur; Görev Yöneticisi'ndeki gibi kapatılır, silinmez |
| Windows bildirim bantları | Kapatılır; bildirimler adadan gelir |
| Başlat'taki Bing, Windows Search | Her biri ayrı ayrı kapatılabilir |
| Sağ tık menüsü | "Kim kilitliyor?" |
| NeoCyber | Aşağıya bak |

## Arama anahtarları tek başına

Tüm kurulumu çalıştırmadan, `araclar\` klasöründen:

| Dosya | Ne yapar |
|---|---|
| `windows-arama-kapat.bat` / `windows-arama-ac.bat` | Windows Search'ü (dizin oluşturmayı) kapatır / açar |
| `bing-arama-kapat.bat` / `bing-arama-ac.bat` | Başlat aramasındaki internet sonuçlarını kapatır / açar |

## NeoCyber varsa ve yoksa

NeoCyber ayrı bir projedir; bu depoya **dahil değildir** ve kurulmaz.

### NeoCyber zaten kuruluysa

`kur.bat`, `C:\ProgramData\NeoCyber` klasörünü bulur ve panele bağlamayı önerir. Onaylarsan `C:\Program Files\NeoWindows` içine iki betik ve 5 dakikada bir SYSTEM yetkisiyle durum özeti yazan bir görev eklenir (ağ adı ve MAC adresi yazılmaz). Sekme durumu gösterir, NeoCyber'i açıp kapatabilir; Windows her seferinde onay ister. NeoCyber'in kendi dosyaları değişmez.

### Kurulu değilse

NeoCyber sekmesine tıkladığında "NeoCyber yüklü değil" yazar ve depo bağlantısı görünür. Oradan kurduktan sonra `kur.bat` dosyasını tekrar çalıştır.

## Sonrasında

- **`bakim.bat`**: programlar, çoğunlukla güncellemeden sonra, kendini açılışa yeniden eklemeyi sever. Bu betik daha önce kapattıklarını tekrar kapatır, yenileri sorar ve Everything ayarlarını yeniden uygulayabilir.
- **`kaldir.bat`**: kurulumun kaydettiği değişiklikleri geri alır. Everything ve NeoCyber kurulu kalır.

## Bilmekte fayda var

- PixelPerch ile birlikte kullanma: aynı kimliği paylaşırlar, yalnızca biri çalışır.
- Otomatik güncelleme kapalıdır; PixelPerch'ün sürümleri bu yapının yerine geçerdi. Yeni sürümleri bu depodan al.
- Bildirimleri okuyabilmek için Windows, uygulamanın bir paket kimliği olmasını ister. Panel, PixelPerch'ün küçük paketinin sertifikasına (`CN=PixelPerch Dev`, bilgisayarın *Güvenilen Kişiler* deposu) güvenilmesi için bir kez yönetici onayı ister. `kaldir.bat` bunu kaldırabilir.
- Güç profilleri ekran parlaklığını ve yenileme hızını kendiliğinden değiştirir. İstemiyorsan `data\profiles.toml` içinde `auto = false` yap.
- Ayarların ve geçmişin programın yanındaki `data` klasöründe kalır. İnternete çıkan özellikler PixelPerch'ünkilerdir ([panel/PRIVACY.md](panel/PRIVACY.md)); NeoCyber sekmesi açıkken ayrıca Discord, YouTube ve Steam erişimini dener.
- NeoWindows'un eklediği yazılar İngilizce ve Türkçedir.

## Klasör yapısı

```
panel/    panelin kaynak kodu (Rust)
araclar/  arama anahtarları
setup/    kurulum, bakım, kaldırma, derleme ve paketleme betikleri
*.bat     çalıştırdıkların
```

## Yapay zekâ yardımıyla düzenlemek

[AGENTS.md](AGENTS.md) (İngilizce), bir kodlama asistanına hangi ayarın nerede olduğunu ve neye dokunmaması gerektiğini anlatır. Depoyu ona ver ve ne istediğini söyle.

## Sürüm yayınlamak

1. `derle.bat`
2. `paketle.bat`, `dist\NeoWindows-win-x64.zip` dosyasını hazırlar ve SHA-256 değerini yazar.
3. İkisini GitHub'da yeni bir sürüme ekle.

## Teşekkür ve lisans

MIT, bkz. [LICENSE](LICENSE). Panel, Rover1218'in [PixelPerch](https://github.com/Rover1218/PixelPerch) projesi üzerine kuruludur. Ctrl ile sürükleyince açılan halka, KnifeLemon'ın [Filee](https://github.com/KnifeLemon/Filee) programındaki radyal menüden esinlenmiştir; bu panel için baştan yazılmıştır. Dosya araması için voidtools'un [Everything](https://www.voidtools.com) programı kullanılır; ayrıca kurulur.
