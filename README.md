# tinyasr-dictate

**Hex** tarzında çalışan, **%100 çevrimdışı (internetsiz)**, ultra hafif Windows sesli dikte uygulaması (`tinyasr-dictate.exe`) ve komut satırı ses/video çeviri aracı (`tinyasr-cli.exe`).

[dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) motoru ve [TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR) INT4 Zipformer modelleri üzerine kurulmuştur. Türkçe hazır gelir; 75 dili destekler.

> **English summary:** Lightweight, fully offline, Hex-style Windows system-tray dictation app (`tinyasr-dictate.exe`) and CLI transcriber (`tinyasr-cli.exe`) built on top of [`dkaraush/tinyasr`](https://github.com/dkaraush/tinyasr) and [`TelegramMessenger/TinyASR`](https://huggingface.co/TelegramMessenger/TinyASR). Ready for Turkish out of the box (~60 MiB RAM, >50× real-time on CPU), portable ZIP available in Releases.

---

## Öne Çıkan Özellikler

- **Tamamen çevrimdışı:** Kurulum sonrası hiçbir bulut API'sine veya internete ihtiyaç duymaz.
- **Çok hafif ve hızlı:** ~1.15 MB `.exe`, ~60 MiB RAM, CPU üzerinde **50×+ gerçek zamanlı** (5.76 sn Türkçe ses → ~112 ms).
- **Hex benzeri deneyim:** Bas-konuş, çift dokun-kilitle (eller serbest), `Esc` ile iptal ve odağı çalmayan üst-orta yüzen durum kapsülü.
- **Otomatik yapıştırma & pano koruma:** Çevrilen Türkçe metni imlecin olduğu yere yapıştırır (`Ctrl+V`) ve isteğe bağlı olarak önceki panoyu geri yükler.
- **CLI aracı dahil:** Ses/video dosyalarını (`.wav`, `.mp3`, `.m4a`, `.mp4`, `.mkv` vb. `ffmpeg` ile) metne, `.txt` veya zaman damgalı `.srt` altyazıya çevirir.

---

## Hızlı Kurulum (Son Kullanıcılar)

Rust, Git veya Python kurmanıza gerek **yoktur**:

1. [Releases](https://github.com/alihaber/tinyasr-dictate/releases/latest) sayfasından **`tinyasr-dictate-v0.1.0-win64-tr.zip`** dosyasını indirin.
2. ZIP arşivini istediğiniz bir klasöre çıkarın (ör. `C:\Tools\tinyasr`).
3. **`tinyasr-dictate.exe`** dosyasına çift tıklayın. Sistem tepsisinde koyu yuvarlak mavi mikrofon simgesi görünecektir.

Detaylı Türkçe rehber için: [KULLANIM_KILAVUZU.md](KULLANIM_KILAVUZU.md)

---

## Kısayollar (`tinyasr-dictate.exe`)

| İşlem | Varsayılan Kısayol | Açıklama |
| --- | --- | --- |
| Bas-konuş | `Ctrl + Alt + Space` | Basılı tutup konuşun; bırakınca aktif pencereye yapıştırır |
| Kilitle (eller serbest) | Çift dokun (`Ctrl + Alt + Space`) | İki kez hızlı dokununca kilitlenir; tekrar basınca durur ve çevirir |
| İptal | `Esc` | Kaydı çöpe atar, hiçbir şey yapıştırmaz |

Tepsi simgesine **sağ tıklayarak** kısayolu `Ctrl + Space`, `Ctrl + Shift + Space` veya `F8` olarak değiştirebilir; ses efektlerini, pano korumayı, son çeviriyi kopyalamayı ve geçmişi (`history.txt`) yönetebilirsiniz.

---

## Komut Satırı Kullanımı (`tinyasr-cli.exe`)

```powershell
# Ekrana yazdır
.\tinyasr-cli.exe "kayit.mp3" --lang tr

# Altyazı (.srt) ve düz metin (.txt) kaydet
.\tinyasr-cli.exe "video.mp4" --lang tr --srt --txt

# Kelime zaman damgaları
.\tinyasr-cli.exe "not.wav" --timestamps
```

*(16 kHz mono 16-bit PCM `.wav` doğrudan okunur; diğer formatlar için bilgisayarda `ffmpeg` kurulu olmalıdır.)*

---

## Başka Dil Ekleme (Örn. İngilizce)

Kurulumdaki `setup.ps1` ile yalnızca istediğiniz dil paketini indirip açabilirsiniz (Python gerekmez):

```powershell
powershell -ExecutionPolicy Bypass -File .\setup.ps1 -ModelPack en-ru-uk -ModelsOnly
```

Diğer tüm dil paketlerinin adlarını [dkaraush/tinyasr/models](https://github.com/dkaraush/tinyasr/tree/main/models) veya [TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR) sayfasında görebilirsiniz.

---

## Kaynaktan Derleme (Geliştiriciler)

Gereksinimler: **Git for Windows**, **Rust (`cargo`, `x86_64-pc-windows-msvc`)** ve MSVC derleme araçları.

```powershell
git clone https://github.com/alihaber/tinyasr-dictate.git
cd tinyasr-dictate
powershell -ExecutionPolicy Bypass -File .\setup.ps1
```

`setup.ps1`, 2 GB'lık upstream reposunu komple klonlamak yerine `dkaraush/tinyasr` kaynak kodunu **sparse-checkout** ile indirir, seçili dil modelini (~34 MB) açar, `app/` projesini `--release` olarak derler ve `tinyasr-dictate.exe` ile `tinyasr-cli.exe` dosyalarını ana klasöre kopyalar.

---

## Atıflar ve Lisanslar

Bu proje **Apache License 2.0** ile lisanslanmıştır ([LICENSE](LICENSE), [NOTICE](NOTICE)). Kullandığı açık kaynak bileşenler ve modeller:

- **Çekirdek ASR motoru:** [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) — Dmytro Karaush (**Apache License 2.0**)
- **Ön eğitimli INT4 Zipformer modelleri:** [TelegramMessenger/TinyASR (Hugging Face)](https://huggingface.co/TelegramMessenger/TinyASR) (**Apache License 2.0**)
- **Eğitim veri kümesi:** Ağırlıklı olarak [YODAS v3](https://huggingface.co/datasets/espnet/yodas3) (ESPnet, **CC BY 3.0**)
- **Ses etkinliği algılama (VAD):** [Silero VAD](https://github.com/snakers4/silero-vad) (**MIT License**)
