use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use tinyasr::Word;
use tinyasr_app::asr::{AsrEngine, format_words};
use tinyasr_app::config::AppConfig;
use tinyasr_app::log;

struct CliArgs {
    input: PathBuf,
    lang: String,
    model: String,
    beam: usize,
    threads: usize,
    srt: bool,
    txt: bool,
    timestamps: bool,
}

fn usage() {
    eprintln!("Kullanım: tinyasr-cli.exe <ses/video_dosyası> [seçenekler]");
    eprintln!("Seçenekler:");
    eprintln!("  --lang <kod>     Dil kodu (varsayılan: tr)");
    eprintln!("  --model <dosya>  Model dosyası (varsayılan: tr-az.tzf)");
    eprintln!("  --beam <sayı>    Beam genişliği (varsayılan: 4)");
    eprintln!("  --threads <sayı> İş parçacığı sayısı (varsayılan: 4)");
    eprintln!("  --srt            Zaman damgalı .srt dosyası yazar");
    eprintln!("  --txt            Düz metin .txt dosyası yazar");
    eprintln!("  --timestamps     Kelime zaman damgalarını ekrana basar");
}

fn parse_args() -> Result<CliArgs, String> {
    let cfg = AppConfig::load_or_default(&log::config_path());
    let mut args = std::env::args().skip(1);
    let mut input = None;
    let mut lang = cfg.language;
    let mut model = cfg.model;
    let mut beam = cfg.beam;
    let mut threads = cfg.threads;
    let mut srt = false;
    let mut txt = false;
    let mut timestamps = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                usage();
                std::process::exit(0);
            }
            "--lang" => lang = args.next().ok_or("--lang değeri eksik")?,
            "--model" => model = args.next().ok_or("--model değeri eksik")?,
            "--beam" => {
                beam = args
                    .next()
                    .ok_or("--beam değeri eksik")?
                    .parse::<usize>()
                    .map_err(|_| "--beam geçerli bir sayı olmalı")?;
            }
            "--threads" => {
                threads = args
                    .next()
                    .ok_or("--threads değeri eksik")?
                    .parse::<usize>()
                    .map_err(|_| "--threads geçerli bir sayı olmalı")?;
            }
            "--srt" => srt = true,
            "--txt" => txt = true,
            "--timestamps" => timestamps = true,
            other if other.starts_with('-') => return Err(format!("Bilinmeyen seçenek: {other}")),
            other => {
                if input.is_none() {
                    input = Some(PathBuf::from(other));
                } else {
                    return Err(format!("Birden fazla giriş dosyası verildi: {other}"));
                }
            }
        }
    }

    let input = input.ok_or("Lütfen bir ses veya video dosyası belirtin.")?;
    Ok(CliArgs {
        input,
        lang,
        model,
        beam,
        threads,
        srt,
        txt,
        timestamps,
    })
}

/// Doğrudan 16 kHz mono 16-bit PCM WAV ise hızlıca belleğe alır.
fn try_read_wav_16k_mono(path: &Path) -> Option<Vec<f32>> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    if ext != "wav" {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut pos = 12usize;
    let mut fmt_ok = false;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let sz = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().ok()?) as usize;
        pos += 8;
        if pos + sz > bytes.len() {
            return None;
        }
        if id == b"fmt " && sz >= 16 {
            let fmt = u16::from_le_bytes(bytes[pos..pos + 2].try_into().ok()?);
            let ch = u16::from_le_bytes(bytes[pos + 2..pos + 4].try_into().ok()?);
            let sr = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().ok()?);
            let bps = u16::from_le_bytes(bytes[pos + 14..pos + 16].try_into().ok()?);
            if fmt != 1 || ch != 1 || sr != 16_000 || bps != 16 {
                return None;
            }
            fmt_ok = true;
        } else if id == b"data" && fmt_ok {
            let data = &bytes[pos..pos + sz];
            let mut out = Vec::with_capacity(data.len() / 2);
            for chunk in data.chunks_exact(2) {
                let s = i16::from_le_bytes([chunk[0], chunk[1]]);
                out.push(s as f32 / 32_768.0);
            }
            return Some(out);
        }
        pos += sz + (sz % 2);
    }
    None
}

fn load_audio_ffmpeg(path: &Path) -> Result<Vec<f32>, String> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-ar", "16000", "-ac", "1", "-f", "f32le", "-"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("ffmpeg çalıştırılamadı: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("ffmpeg hatası: {}", err.trim()));
    }
    let mut samples = Vec::with_capacity(out.stdout.len() / 4);
    for chunk in out.stdout.chunks_exact(4) {
        samples.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    Ok(samples)
}

fn fmt_srt_time(sec: f32) -> String {
    let ms_total = (sec.max(0.0) * 1000.0).round() as u64;
    let h = ms_total / 3_600_000;
    let m = (ms_total % 3_600_000) / 60_000;
    let s = (ms_total % 60_000) / 1000;
    let ms = ms_total % 1000;
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

fn build_srt(words: &[Word]) -> String {
    let mut cues: Vec<(f32, f32, String)> = Vec::new();
    let mut cur_words: Vec<Word> = Vec::new();
    for w in words {
        let gap = cur_words
            .last()
            .map(|prev| w.start - prev.end)
            .unwrap_or(0.0);
        let flush_before = !cur_words.is_empty() && (gap > 1.2 || w.text.starts_with('\n'));
        if flush_before {
            let start = cur_words.first().unwrap().start;
            let end = cur_words.last().unwrap().end.max(start + 0.4);
            let txt = format_words(&cur_words);
            if !txt.is_empty() {
                cues.push((start, end, txt));
            }
            cur_words.clear();
        }
        cur_words.push(w.clone());
        let ends_sentence = w.text.ends_with(['.', '?', '!']);
        if ends_sentence || cur_words.len() >= 12 {
            let start = cur_words.first().unwrap().start;
            let end = cur_words.last().unwrap().end.max(start + 0.4);
            let txt = format_words(&cur_words);
            if !txt.is_empty() {
                cues.push((start, end, txt));
            }
            cur_words.clear();
        }
    }
    if !cur_words.is_empty() {
        let start = cur_words.first().unwrap().start;
        let end = cur_words.last().unwrap().end.max(start + 0.4);
        let txt = format_words(&cur_words);
        if !txt.is_empty() {
            cues.push((start, end, txt));
        }
    }
    let mut out = String::new();
    for (idx, (s, e, txt)) in cues.iter().enumerate() {
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            idx + 1,
            fmt_srt_time(*s),
            fmt_srt_time(*e),
            txt.replace('\n', " ").trim()
        ));
    }
    out
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    if !args.input.is_file() {
        return Err(format!("Dosya bulunamadı: {}", args.input.display()));
    }

    let t_load = Instant::now();
    let engine = AsrEngine::load(&log::models_dir(), &args.model, args.threads)?;
    let load_ms = t_load.elapsed().as_millis();

    let samples = try_read_wav_16k_mono(&args.input)
        .ok_or_else(|| String::new())
        .or_else(|_| load_audio_ffmpeg(&args.input))?;
    let audio_s = samples.len() as f32 / 16_000.0;

    let t_dec = Instant::now();
    let words = engine.transcribe_words(&samples, &args.lang, args.beam)?;
    let dec_s = t_dec.elapsed().as_secs_f32().max(0.0001);
    let text = format_words(&words);

    if args.timestamps {
        for w in &words {
            println!("[{:>6.2} - {:>6.2}] {}", w.start, w.end, w.text);
        }
    } else {
        println!("{text}");
    }

    if args.txt {
        let out_path = args.input.with_extension("txt");
        fs::write(&out_path, format!("{text}\n"))
            .map_err(|e| format!("TXT yazılamadı: {e}"))?;
        eprintln!("TXT kaydedildi: {}", out_path.display());
    }
    if args.srt {
        let out_path = args.input.with_extension("srt");
        fs::write(&out_path, build_srt(&words))
            .map_err(|e| format!("SRT yazılamadı: {e}"))?;
        eprintln!("SRT kaydedildi: {}", out_path.display());
    }

    let speed = audio_s / dec_s;
    eprintln!(
        "Model: {} ms | Ses: {:.2} s | Çözüm: {:.0} ms ({:.1}x gerçek zamanlı)",
        load_ms,
        audio_s,
        dec_s * 1000.0,
        speed
    );
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Hata: {e}");
        std::process::exit(1);
    }
}
