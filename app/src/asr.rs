use std::path::Path;
use tinyasr::{Models, Transcription, Word};

pub struct AsrEngine {
    models: Models,
    pub para_loaded: bool,
}

impl AsrEngine {
    /// Model dosyalarını (`<model_name>`, `silero_vad.onnx`, isteğe bağlı `tinypar.tpar`) diskten yükler.
    pub fn load(models_dir: &Path, model_name: &str, threads: usize) -> Result<Self, String> {
        let asr_path = models_dir.join(model_name);
        let vad_path = models_dir.join("silero_vad.onnx");
        if !asr_path.is_file() {
            return Err(format!("Dil modeli bulunamadı: {}", asr_path.display()));
        }
        if !vad_path.is_file() {
            return Err(format!("VAD modeli bulunamadı: {}", vad_path.display()));
        }
        let mut models = Models::load_file(&asr_path, &vad_path).map_err(|e| e.to_string())?;
        let para_path = models_dir.join("tinypar.tpar");
        let para_loaded = if para_path.is_file() {
            models
                .set_para_file(Some(&para_path))
                .map_err(|e| e.to_string())?;
            true
        } else {
            false
        };
        if threads > 1 {
            models.set_threads(threads);
        }
        Ok(Self {
            models,
            para_loaded,
        })
    }

    pub fn langs(&self) -> Vec<String> {
        self.models.langs().into_iter().map(String::from).collect()
    }

    /// 16 kHz mono f32 ses örneklerini kelime zaman damgalarıyla çözer.
    pub fn transcribe_words(
        &self,
        samples: &[f32],
        lang: &str,
        beam: usize,
    ) -> Result<Vec<Word>, String> {
        if samples.is_empty() {
            return Ok(Vec::new());
        }
        let mut tx = Transcription::new(&self.models, lang, beam.max(1))?;
        const CHUNK: usize = 16_000 * 10;
        let mut words = Vec::new();
        for chunk in samples.chunks(CHUNK) {
            tx.push(chunk);
            for piece in tx.by_ref() {
                words.extend(piece);
            }
        }
        tx.finish();
        for piece in tx {
            words.extend(piece);
        }
        Ok(words)
    }

    pub fn transcribe(&self, samples: &[f32], lang: &str, beam: usize) -> Result<String, String> {
        let words = self.transcribe_words(samples, lang, beam)?;
        Ok(format_words(&words))
    }
}

/// Kelimeleri `join` bayrağına ve paragraf satır sonlarına dikkat ederek okunaklı metne birleştirir.
pub fn format_words(words: &[Word]) -> String {
    let mut out = String::new();
    for w in words {
        let t = w.text.as_str();
        if t.is_empty() {
            continue;
        }
        let needs_space = !w.join
            && !out.is_empty()
            && !out.ends_with('\n')
            && !out.ends_with(' ')
            && !t.starts_with('\n')
            && !t.starts_with(' ');
        if needs_space {
            out.push(' ');
        }
        out.push_str(t);
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, join: bool) -> Word {
        Word {
            text: text.to_string(),
            start: 0.0,
            end: 0.5,
            join,
        }
    }

    #[test]
    fn formats_turkish_words_and_joins() {
        let words = vec![
            word("Merhaba,", false),
            word("bugün", false),
            word("hava", false),
            word("çok", false),
            word("güzel.", false),
            word("\n\n", true),
            word("Test", false),
            word("tamam", false),
            word("!", true),
        ];
        assert_eq!(format_words(&words), "Merhaba, bugün hava çok güzel.\n\nTest tamam!");
    }

    #[test]
    fn handles_empty_and_leading_newline() {
        assert_eq!(format_words(&[]), "");
        let words = vec![word("Birinci", false), word("\nİkinci", false)];
        assert_eq!(format_words(&words), "Birinci\nİkinci");
    }
}
