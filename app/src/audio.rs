use std::f32::consts::TAU;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows_sys::Win32::Media::MMSYSERR_NOERROR;
use windows_sys::Win32::Media::Audio::{
    HWAVEIN, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, WHDR_DONE,
    waveInAddBuffer, waveInClose, waveInOpen, waveInPrepareHeader, waveInReset, waveInStart,
    waveInStop, waveInUnprepareHeader, waveOutClose, waveOutOpen, waveOutPrepareHeader,
    waveOutUnprepareHeader, waveOutWrite,
};
use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};

const SAMPLE_RATE: u32 = 16_000;
const CHANNELS: u16 = 1;
const BITS_PER_SAMPLE: u16 = 16;
const BUF_COUNT: usize = 4;
const BUF_SAMPLES: usize = 800; // 50 ms @ 16 kHz

#[derive(Clone, Copy, Debug)]
pub enum ChimeKind {
    Start,
    Stop,
    Cancel,
}

pub struct MicRecorder {
    stop_flag: Arc<AtomicBool>,
    event: isize,
    level: Arc<AtomicU32>,
    samples: Arc<Mutex<Vec<f32>>>,
    worker: Option<JoinHandle<()>>,
}

impl MicRecorder {
    pub fn start(level: Arc<AtomicU32>) -> Result<Self, String> {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let samples = Arc::new(Mutex::new(Vec::with_capacity(SAMPLE_RATE as usize * 15)));

        let event = unsafe { CreateEventW(ptr::null(), 0, 0, ptr::null()) };
        if event.is_null() {
            return Err("Mikrofon olayı oluşturulamadı.".into());
        }
        let event_addr = event as isize;

        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let stop_c = Arc::clone(&stop_flag);
        let level_c = Arc::clone(&level);
        let samples_c = Arc::clone(&samples);

        let worker = thread::spawn(move || {
            let ev = event_addr as *mut core::ffi::c_void;
            let wfx = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM as u16,
                nChannels: CHANNELS,
                nSamplesPerSec: SAMPLE_RATE,
                nAvgBytesPerSec: SAMPLE_RATE * u32::from(CHANNELS) * u32::from(BITS_PER_SAMPLE / 8),
                nBlockAlign: CHANNELS * (BITS_PER_SAMPLE / 8),
                wBitsPerSample: BITS_PER_SAMPLE,
                cbSize: 0,
            };

            let mut hwi: HWAVEIN = ptr::null_mut();
            let rc = unsafe {
                waveInOpen(
                    &mut hwi,
                    WAVE_MAPPER,
                    &wfx,
                    ev as usize,
                    0,
                    CALLBACK_EVENT_FLAG,
                )
            };
            if rc != MMSYSERR_NOERROR || hwi.is_null() {
                let _ = ready_tx.send(Err(format!("Mikrofon açılamadı (hata kodu: {rc}).")));
                return;
            }

            let mut raw_bufs: Vec<Vec<i16>> = (0..BUF_COUNT).map(|_| vec![0i16; BUF_SAMPLES]).collect();
            let mut headers: Vec<WAVEHDR> = (0..BUF_COUNT)
                .map(|i| WAVEHDR {
                    lpData: raw_bufs[i].as_mut_ptr() as *mut u8,
                    dwBufferLength: (BUF_SAMPLES * 2) as u32,
                    dwBytesRecorded: 0,
                    dwUser: 0,
                    dwFlags: 0,
                    dwLoops: 0,
                    lpNext: ptr::null_mut(),
                    reserved: 0,
                })
                .collect();

            for hdr in &mut headers {
                let prep = unsafe {
                    waveInPrepareHeader(hwi, hdr, core::mem::size_of::<WAVEHDR>() as u32)
                };
                if prep != MMSYSERR_NOERROR {
                    unsafe { waveInClose(hwi) };
                    let _ = ready_tx.send(Err(format!("Mikrofon tamponu hazırlanamadı ({prep}).")));
                    return;
                }
                let add = unsafe {
                    waveInAddBuffer(hwi, hdr, core::mem::size_of::<WAVEHDR>() as u32)
                };
                if add != MMSYSERR_NOERROR {
                    unsafe {
                        waveInReset(hwi);
                        for h in &mut headers {
                            waveInUnprepareHeader(hwi, h, core::mem::size_of::<WAVEHDR>() as u32);
                        }
                        waveInClose(hwi);
                    }
                    let _ = ready_tx.send(Err(format!("Mikrofon tamponu eklenemedi ({add}).")));
                    return;
                }
            }

            let start_rc = unsafe { waveInStart(hwi) };
            if start_rc != MMSYSERR_NOERROR {
                unsafe {
                    waveInReset(hwi);
                    for h in &mut headers {
                        waveInUnprepareHeader(hwi, h, core::mem::size_of::<WAVEHDR>() as u32);
                    }
                    waveInClose(hwi);
                }
                let _ = ready_tx.send(Err(format!("Kayıt başlatılamadı ({start_rc}).")));
                return;
            }

            let _ = ready_tx.send(Ok(()));

            let mut smoothed = 0.0f32;
            let drain_done = |headers: &mut [WAVEHDR],
                              raw_bufs: &[Vec<i16>],
                              requeue: bool,
                              smoothed: &mut f32| {
                for (i, hdr) in headers.iter_mut().enumerate() {
                    if (hdr.dwFlags & WHDR_DONE) == 0 {
                        continue;
                    }
                    let n = (hdr.dwBytesRecorded as usize / 2).min(raw_bufs[i].len());
                    if n > 0 {
                        let mut sum_sq = 0.0f32;
                        let mut local = Vec::with_capacity(n);
                        for &s in &raw_bufs[i][..n] {
                            let f = s as f32 / 32_768.0;
                            sum_sq += f * f;
                            local.push(f);
                        }
                        let rms = (sum_sq / n as f32).sqrt();
                        let scaled = (rms * 5.0).clamp(0.0, 1.0);
                        *smoothed = *smoothed * 0.45 + scaled * 0.55;
                        level_c.store(smoothed.to_bits(), Ordering::Relaxed);
                        if let Ok(mut guard) = samples_c.lock() {
                            guard.extend_from_slice(&local);
                        }
                    }
                    if requeue {
                        hdr.dwBytesRecorded = 0;
                        unsafe {
                            waveInAddBuffer(hwi, hdr, core::mem::size_of::<WAVEHDR>() as u32);
                        }
                    }
                }
            };

            while !stop_c.load(Ordering::Relaxed) {
                let w = unsafe { WaitForSingleObject(ev, 100) };
                if w == WAIT_OBJECT_0 {
                    drain_done(&mut headers, &raw_bufs, !stop_c.load(Ordering::Relaxed), &mut smoothed);
                }
            }

            unsafe {
                waveInStop(hwi);
                waveInReset(hwi);
            }
            drain_done(&mut headers, &raw_bufs, false, &mut smoothed);
            level_c.store(0.0f32.to_bits(), Ordering::Relaxed);

            unsafe {
                for h in &mut headers {
                    waveInUnprepareHeader(hwi, h, core::mem::size_of::<WAVEHDR>() as u32);
                }
                waveInClose(hwi);
            }
        });

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                stop_flag,
                event: event_addr,
                level,
                samples,
                worker: Some(worker),
            }),
            Ok(Err(e)) => {
                let _ = worker.join();
                unsafe { CloseHandle(event) };
                Err(e)
            }
            Err(_) => {
                let _ = worker.join();
                unsafe { CloseHandle(event) };
                Err("Mikrofon iş parçacığı başlatılamadı.".into())
            }
        }
    }

    pub fn stop(mut self) -> Vec<f32> {
        self.stop_flag.store(true, Ordering::SeqCst);
        unsafe {
            SetEvent(self.event as *mut core::ffi::c_void);
        }
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
        unsafe {
            CloseHandle(self.event as *mut core::ffi::c_void);
        }
        self.event = 0;
        self.level.store(0.0f32.to_bits(), Ordering::Relaxed);
        let mut out = self.samples.lock().map(|mut g| core::mem::take(&mut *g)).unwrap_or_default();
        // Küçük kuyruk taşmalarını kırpmamak için boşsa doğrudan dön
        if out.len() > SAMPLE_RATE as usize * 300 {
            out.truncate(SAMPLE_RATE as usize * 300);
        }
        out
    }
}

impl Drop for MicRecorder {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if self.event != 0 {
            unsafe {
                SetEvent(self.event as *mut core::ffi::c_void);
            }
        }
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
        if self.event != 0 {
            unsafe {
                CloseHandle(self.event as *mut core::ffi::c_void);
            }
            self.event = 0;
        }
    }
}

const CALLBACK_EVENT_FLAG: u32 = windows_sys::Win32::Media::Audio::CALLBACK_EVENT;

/// Yumuşak başlangıç/bitiş/iptal ses efekti çalar (arka planda, arayüzü bloklamaz).
pub fn play_chime(kind: ChimeKind) {
    thread::spawn(move || {
        let mut pcm = build_chime_pcm(kind);
        let wfx = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: SAMPLE_RATE,
            nAvgBytesPerSec: SAMPLE_RATE * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut hwo: HWAVEOUT = ptr::null_mut();
        let rc = unsafe { waveOutOpen(&mut hwo, WAVE_MAPPER, &wfx, 0, 0, 0) };
        if rc != MMSYSERR_NOERROR || hwo.is_null() {
            return;
        }
        let mut hdr = WAVEHDR {
            lpData: pcm.as_mut_ptr() as *mut u8,
            dwBufferLength: (pcm.len() * 2) as u32,
            dwBytesRecorded: 0,
            dwUser: 0,
            dwFlags: 0,
            dwLoops: 0,
            lpNext: ptr::null_mut(),
            reserved: 0,
        };
        unsafe {
            if waveOutPrepareHeader(hwo, &mut hdr, core::mem::size_of::<WAVEHDR>() as u32)
                == MMSYSERR_NOERROR
            {
                if waveOutWrite(hwo, &mut hdr, core::mem::size_of::<WAVEHDR>() as u32)
                    == MMSYSERR_NOERROR
                {
                    for _ in 0..40 {
                        if (hdr.dwFlags & WHDR_DONE) != 0 {
                            break;
                        }
                        thread::sleep(Duration::from_millis(10));
                    }
                }
                waveOutUnprepareHeader(hwo, &mut hdr, core::mem::size_of::<WAVEHDR>() as u32);
            }
            waveOutClose(hwo);
        }
    });
}

fn build_chime_pcm(kind: ChimeKind) -> Vec<i16> {
    let tones: &[(f32, f32, f32)] = match kind {
        ChimeKind::Start => &[(523.0, 0.045, 0.12), (740.0, 0.060, 0.11)],
        ChimeKind::Stop => &[(660.0, 0.045, 0.10), (466.0, 0.060, 0.10)],
        ChimeKind::Cancel => &[(320.0, 0.085, 0.11)],
    };
    let mut pcm = Vec::new();
    for &(freq, dur_s, amp) in tones {
        let count = (SAMPLE_RATE as f32 * dur_s) as usize;
        for i in 0..count {
            let t = i as f32 / SAMPLE_RATE as f32;
            let prog = i as f32 / count.max(1) as f32;
            // Tıklama olmaması için yumuşak sinüs zarfı
            let env = (prog * std::f32::consts::PI).sin().powf(0.75);
            let sample = (TAU * freq * t).sin() * amp * env;
            pcm.push((sample * 32_767.0) as i16);
        }
    }
    pcm
}
