# TinyASR Türkçe Kullanım Kılavuzu

Bu klasör, **tamamen çevrimdışı (internetsiz)** çalışan Türkçe ses tanıma (konuşmayı yazıya çevirme) araçlarını içerir. Hex'e benzer şekilde mikrofondan konuşup yazıyı doğrudan imlecin olduğu yere yapıştırabilir veya ses/video dosyalarını metne ve altyazıya çevirebilirsiniz.

---

## 1. Klasör İçeriği

| Dosya / Klasör | Açıklama |
| --- | --- |
| `tinyasr-dictate.exe` | Arka planda sistem tepsisinde çalışan canlı dikte uygulaması (Hex benzeri). |
| `tinyasr-cli.exe` | Ses ve video dosyalarını metne veya `.srt`/`.txt` altyazıya çeviren komut satırı aracı. |
| `models\` | Çevrimdışı dil ve yardımcı model dosyaları (`tr-az.tzf`, `silero_vad.onnx`, `tinypar.tpar`). |
| `config.json` | Uygulama ve CLI varsayılan ayarları (kısayol, dil, model, beam, ses efekti vb.). |
| `history.txt` | `tinyasr-dictate.exe` ile yapılan tüm çevirilerin zaman damgalı geçmişi (ilk çeviride oluşur). |
| `tinyasr-dictate.log` | Başlatma, model yükleme, çeviri süreleri ve olası hataların kaydedildiği günlük dosyası. |
| `upstream\` | `dkaraush/tinyasr` kaynak kodları. |
| `app\` | Bu Windows uygulamasının ve CLI aracının Rust kaynak kodları. |

---

## 2. Canlı Dikte Uygulaması (`tinyasr-dictate.exe`)

### Başlatma
`O:\YZ-Program\tinyasr\tinyasr-dictate.exe` dosyasına çift tıklayın. Uygulama pencere açmadan **sağ alt sistem tepsisinde** koyu yuvarlak mavi mikrofon simgesiyle başlar. İlk açılışta model belleğe yaklaşık **150 ms** içinde yüklenir ve hazır olduğunda bildirim çıkar.

> Uygulama tek kopya olarak çalışır; yanlışlıkla ikinci kez açarsanız çift çalışmaz.

### Kullanım Kısayolları

Varsayılan kısayol: **`Ctrl + Alt + Space`**

*(Bilgisayarınızdaki Hex `Ctrl + Space` kullandığı için çakışmaması adına varsayılan olarak `Ctrl + Alt + Space` seçilmiştir. Türkçe Q klavyedeki `AltGr` tuşuyla çakışmaz.)*

- **Bas-konuş:** Herhangi bir metin kutusuna tıklayın, **`Ctrl + Alt + Space`** tuşlarına basılı tutup konuşun. Tuşu bıraktığınızda ses çözümlenir ve metin otomatik olarak imlecin bulunduğu yere yapıştırılır (`Ctrl+V`).
- **Çift dokun ve kilitle (eller serbest):** Kısayola kısa aralıkla **iki kez** hızlıca dokunduğunuzda (ilk bırakıştan sonra 350 ms içinde ikinci basış) kayıt kilitlenir (`Kilitli · Dinliyor`). Elinizi tuşlardan çekip rahatça konuşabilirsiniz; durdurup çevirmek için kısayola tekrar basın (`F8` modunda sadece `F8` tuşuna basmak yeterlidir).
- **İptal et:** Kayıt veya kilitli mod sırasında **`Esc`** tuşuna basarsanız kayıt iptal edilir ve hiçbir şey yapıştırılmaz.

### Yüzen Durum Kapsülü
Ekranın üst orta kısmında odağı çalmadan (`WS_EX_NOACTIVATE`) görünen küçük kapsül mevcut durumu gösterir:

| Nokta Rengi | Etiket | Anlamı |
| --- | --- | --- |
| Kırmızı | `Dinliyor...` | Bas-konuş kaydı aktif (canlı ses seviye çubukları hareket eder). |
| Turuncu | `Kilitli · Dinliyor` | Eller serbest kilitli kayıt aktif. |
| Açık Mavi | `Çevriliyor...` | Konuşma metne dönüştürülüyor. |
| Gri | `İptal edildi` / `Ses algılanmadı` / `Model yükleniyor...` | Kısa bilgilendirme mesajı (otomatik kaybolur). |

Kayıt veya çeviri yokken kapsül tamamen gizlenir.

### Sistem Tepsisi (Sağ Tık) Menüsü
Sağ alt köşedeki mikrofon simgesine sağ tıklayarak şu işlemleri yapabilirsiniz:

- **Kısayol Seçimi:**
  - `Kısayol: Ctrl + Alt + Space` *(varsayılan)*
  - `Kısayol: Ctrl + Space (Hex kapalıysa)`
  - `Kısayol: Ctrl + Shift + Space`
  - `Kısayol: F8`
- **Ses Efekti:** Kayıt başlangıç, bitiş ve iptalindeki yumuşak ses tonlarını açıp kapatır.
- **Panoyu Koru:** Açıkken, metin yapıştırılmadan önceki pano içeriğinizi saklar ve ~350 ms sonra geri yükler.
- **Son Çeviriyi Kopyala:** Son algılanan metni tekrar panoya kopyalar.
- **Geçmişi Aç:** `history.txt` dosyasını açar.
- **Model Klasörünü Aç:** `models\` klasörünü Gezgin'de açar.
- **Çıkış:** Klavye kancasını ve tepsi simgesini temiz şekilde kapatıp uygulamadan çıkar.

*(Menüden yaptığınız kısayol ve anahtar değişiklikleri `config.json` dosyasına otomatik kaydedilir.)*

---

## 3. Windows Açılışında Otomatik Başlatma

Bilgisayar açıldığında `tinyasr-dictate.exe`'nin kendiliğinden başlaması için:

1. `Win + R` tuşlarına basın, **`shell:startup`** yazıp Enter'a basın.
2. Açılan Başlangıç klasörüne `O:\YZ-Program\tinyasr\tinyasr-dictate.exe` dosyasının **kısayolunu** kopyalayın (sağ tık → *Diğer seçenekleri göster* → *Kısayol oluştur* veya sürüklerken `Alt` tuşunu basılı tutun).
3. İsterseniz kısayolun *Özellikler → Başlama yeri* alanının `O:\YZ-Program\tinyasr` olduğundan emin olun.

---

## 4. Komut Satırı Aracı (`tinyasr-cli.exe`)

Ses veya video dosyalarını topluca ya da hızlıca metne çevirmek için PowerShell/CMD üzerinden kullanabilirsiniz.

- **16 kHz mono 16-bit PCM `.wav`** dosyalarını doğrudan okur.
- Diğer tüm ses ve video biçimlerini (`.mp3`, `.m4a`, `.ogg`, `.flac`, `.mp4`, `.mkv`, `.webm`, farklı örnekleme hızlı `.wav` vb.) bilgisayardaki **`ffmpeg`** aracılığıyla otomatik dönüştürür.

### Parametreler

```text
Kullanım: tinyasr-cli.exe <ses/video_dosyası> [seçenekler]

  --lang <kod>     Dil kodu (varsayılan: config.json içindeki "language", yani tr)
  --model <dosya>  models\ içindeki model dosyası (varsayılan: tr-az.tzf)
  --beam <sayı>    Beam genişliği (varsayılan: 4; 1 en hızlı, 4–8 daha isabetli)
  --threads <sayı> İşlemci iş parçacığı sayısı (varsayılan: 4)
  --srt            Giriş dosyasıyla aynı klasörde zaman damgalı .srt dosyası oluşturur
  --txt            Giriş dosyasıyla aynı klasörde düz metin .txt dosyası oluşturur
  --timestamps     Kelime bazlı başlangıç/bitiş sürelerini ekrana yazar
  -h, --help       Yardım metnini gösterir
```

### Örnek Komutlar

**1. Temel çeviri (çıktıyı ekrana yazar):**
```powershell
O:\YZ-Program\tinyasr\tinyasr-cli.exe "C:\kayitlar\toplanti.mp3" --lang tr
```

**2. Altyazı (`.srt`) ve metin (`.txt`) dosyası oluşturma:**
```powershell
O:\YZ-Program\tinyasr\tinyasr-cli.exe "C:\videolar\ders.mp4" --lang tr --srt --txt
```

**3. Kelime zaman damgalarıyla yazdırma:**
```powershell
O:\YZ-Program\tinyasr\tinyasr-cli.exe "C:\kayitlar\not.wav" --timestamps
```

**4. Daha yüksek doğruluk veya daha fazla hız:**
```powershell
# Daha hızlı (greedy):
O:\YZ-Program\tinyasr\tinyasr-cli.exe "ses.m4a" --beam 1 --threads 4

# Daha dikkatli çözüm:
O:\YZ-Program\tinyasr\tinyasr-cli.exe "ses.m4a" --beam 6 --threads 8
```

---

## 5. `config.json` Ayarları

Örnek içerik:
```json
{
  "hotkey": "ctrl_alt_space",
  "language": "tr",
  "model": "tr-az.tzf",
  "beam": 4,
  "threads": 4,
  "sound_effects": true,
  "restore_clipboard": true,
  "double_tap_lock": true
}
```

| Alan | Varsayılan | Açıklama |
| --- | --- | --- |
| `hotkey` | `"ctrl_alt_space"` | Geçerli değerler: `ctrl_alt_space`, `ctrl_space`, `ctrl_shift_space`, `f8`. |
| `language` | `"tr"` | Tanınacak dil kodu (`tr-az.tzf` içinde `"tr"` ve `"az"` bulunur). |
| `model` | `"tr-az.tzf"` | `models\` klasöründeki `.tzf` model dosya adı. |
| `beam` | `4` | Beam genişliği (`1`–`16`). `1` en hızlıdır, `4` doğruluk/hız dengesi için idealdir. |
| `threads` | `4` | Kullanılacak CPU iş parçacığı sayısı (`1`–`32`). |
| `sound_effects` | `true` | Başlangıç/bitiş/iptal ses tonları. |
| `restore_clipboard` | `true` | Yapıştırma sonrası önceki pano metnini geri yükleme. |
| `double_tap_lock` | `true` | Çift dokunarak eller serbest kayıt kilitleme. |

> `config.json` dosyasını elle düzenledikten sonra değişikliğin geçerli olması için `tinyasr-dictate.exe`'yi kapatıp yeniden başlatın.

---

## 6. İleride İngilizce veya Başka Dil Ekleme

Kurulumda şu an yalnızca Türkçe/Azerice paketi (`tr-az.tzf`) yüklüdür. İleride İngilizce eklemek için (`en-ru-uk.tzf.gz` — İngilizce, Rusça, Ukraynaca; veya alternatif olarak `en-es-it-pt.tzf.gz`):

1. **Modeli indirin ve açın** (PowerShell):
   ```powershell
   Invoke-WebRequest -Uri "https://raw.githubusercontent.com/dkaraush/tinyasr/main/models/en-ru-uk.tzf.gz" -OutFile "O:\YZ-Program\tinyasr\models\en-ru-uk.tzf.gz"
   python -c "import gzip, shutil; f_in=gzip.open(r'O:\YZ-Program\tinyasr\models\en-ru-uk.tzf.gz','rb'); f_out=open(r'O:\YZ-Program\tinyasr\models\en-ru-uk.tzf','wb'); shutil.copyfileobj(f_in, f_out); f_in.close(); f_out.close()"
   Remove-Item "O:\YZ-Program\tinyasr\models\en-ru-uk.tzf.gz"
   ```
   *(Diğer dillerin paket adlarını `https://github.com/dkaraush/tinyasr/tree/main/models` adresinden görebilirsiniz.)*

2. **CLI ile kullanmak için:**
   ```powershell
   O:\YZ-Program\tinyasr\tinyasr-cli.exe "english.mp3" --model en-ru-uk.tzf --lang en
   ```

3. **Canlı dikte (`tinyasr-dictate.exe`) dilini değiştirmek için:**
   `config.json` dosyasında `"model": "en-ru-uk.tzf"` ve `"language": "en"` yapıp uygulamayı yeniden başlatın.

---

## 7. Sorun Giderme

- **Uygulama açılmıyor veya model hatası veriyor:**
  `O:\YZ-Program\tinyasr\tinyasr-dictate.log` dosyasını açıp `[ERROR]` satırlarına bakın. `models\` klasöründe `tr-az.tzf` ve `silero_vad.onnx` dosyalarının bulunduğundan emin olun.
- **Kısayola basınca kayıt başlamıyor / Hex ile çakışıyor:**
  Hex açıkken `Ctrl + Space` yerine varsayılan `Ctrl + Alt + Space` veya `Ctrl + Shift + Space` / `F8` kullanın. Hex'i kapattığınızda tepsi menüsünden `Ctrl + Space` seçeneğine geçebilirsiniz.
- **Mikrofon hatası veya "Ses algılanmadı":**
  Windows *Ayarlar → Gizlilik ve güvenlik → Mikrofon* bölümünde masaüstü uygulamalarına mikrofon izninin açık olduğunu ve doğru giriş cihazının varsayılan seçildiğini kontrol edin. Çok kısa (< 150 ms) basıp bırakmalarda kayıt otomatik atlanır.
- **Yazı yapıştırılmıyor (yönetici pencereleri vb.):**
  Bazı yönetici yetkisiyle çalışan programlar (ör. yönetici CMD/PowerShell) normal yetkili uygulamalardan gelen `Ctrl+V` tuş gönderimini engeller. Bu durumda tepsi menüsünden **Son Çeviriyi Kopyala** seçeneğiyle metni elle yapıştırabilirsiniz.
- **CLI `.mp3`/`.mp4` açarken `ffmpeg` hatası veriyor:**
  `ffmpeg`'in `PATH` üzerinde olduğundan emin olmak için PowerShell'de `ffmpeg -version` komutunu çalıştırın.
- **Yapıştırma sırasında eski pano metnim kayboldu:**
  Tepsi menüsünde **Panoyu Koru** seçeneğinin işaretli olduğundan emin olun. Bazı ağır uygulamalar yapıştırmayı 350 ms'den geç işleyebilir; ayrıca tüm çeviriler her zaman `history.txt` dosyasına kaydedilir.
