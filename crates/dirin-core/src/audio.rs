//! Voice-call audio: 16 kHz mono signed 16-bit PCM.
//!
//! Linux records and plays through PipeWire (pw-record/pw-play) with
//! PulseAudio and ALSA fallbacks. Windows uses cpal (WASAPI).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const SAMPLE_RATE: u32 = 16_000;
pub const CHANNELS: u16 = 1;
/// 20 ms of 16 kHz mono s16le.
pub const CHUNK_BYTES: usize = 640;

pub struct CaptureHandle {
    stop: Arc<AtomicBool>,
    #[cfg(not(windows))]
    child: Arc<std::sync::Mutex<Option<std::process::Child>>>,
}

impl CaptureHandle {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        #[cfg(not(windows))]
        {
            if let Ok(mut guard) = self.child.lock() {
                if let Some(child) = guard.as_mut() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
        }
    }
}

pub struct PlaybackHandle {
    stop: Arc<AtomicBool>,
    #[cfg(not(windows))]
    child: Arc<std::sync::Mutex<Option<std::process::Child>>>,
    #[cfg(windows)]
    queue: Arc<std::sync::Mutex<std::collections::VecDeque<f32>>>,
    #[cfg(windows)]
    out_rate: u32,
}

impl PlaybackHandle {
    pub fn write(&self, pcm: &[u8]) -> Result<(), String> {
        #[cfg(not(windows))]
        {
            use std::io::Write;
            let mut guard = self.child.lock().map_err(|_| "playback lock poisoned".to_string())?;
            let child = guard.as_mut().ok_or("playback stopped")?;
            let stdin = child.stdin.as_mut().ok_or("playback stdin closed")?;
            stdin.write_all(pcm).map_err(|e| format!("audio playback: {e}"))?;
            Ok(())
        }
        #[cfg(windows)]
        {
            let factor = ((self.out_rate as f64 / SAMPLE_RATE as f64).max(1.0).round() as usize).max(1);
            let mut q = self.queue.lock().map_err(|_| "playback lock poisoned".to_string())?;
            for chunk in pcm.chunks_exact(2) {
                let sample = i16::from_le_bytes([chunk[0], chunk[1]]) as f32 / 32768.0;
                for _ in 0..factor {
                    if q.len() < 160_000 {
                        q.push_back(sample);
                    }
                }
            }
            Ok(())
        }
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        #[cfg(not(windows))]
        {
            if let Ok(mut guard) = self.child.lock() {
                if let Some(child) = guard.as_mut() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
        }
    }
}

#[cfg(not(windows))]
fn which(name: &str) -> bool {
    std::process::Command::new("sh")
        .args(["-c", &format!("command -v {} >/dev/null 2>&1", name)])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(not(windows))]
pub fn start_capture<F>(on_chunk: F, on_error: Box<dyn Fn(String) + Send>) -> Result<CaptureHandle, String>
where
    F: Fn(Vec<u8>) + Send + 'static,
{
    use std::io::Read;
    use std::process::{Command, Stdio};

    let candidates: Vec<(&str, Vec<&str>)> = vec![
        ("pw-record", vec!["--raw", "--format=s16", "--rate=16000", "--channels=1", "--latency=20ms", "-"]),
        ("parecord", vec!["--format=s16le", "--rate=16000", "--channels=1", "--raw", "--latency-msec=20"]),
        ("arecord", vec!["-f", "S16_LE", "-r", "16000", "-c", "1", "-t", "raw", "-q"]),
    ];
    let mut last_err = String::new();
    for (cmd, args) in candidates {
        if !which(cmd) {
            continue;
        }
        let mut child = match Command::new(cmd)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(e) => {
                last_err = format!("{cmd}: {e}");
                continue;
            }
        };
        let stdout = child.stdout.take().ok_or("no audio stdout")?;
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let child_handle = Arc::new(std::sync::Mutex::new(Some(child)));
        let child_handle_thread = child_handle.clone();
        std::thread::spawn(move || {
            let mut reader = stdout;
            let mut buf = vec![0u8; CHUNK_BYTES];
            loop {
                if stop_thread.load(Ordering::SeqCst) {
                    break;
                }
                let mut filled = 0;
                while filled < buf.len() {
                    match reader.read(&mut buf[filled..]) {
                        Ok(0) => break,
                        Ok(n) => filled += n,
                        Err(_) => break,
                    }
                }
                if filled < buf.len() {
                    break;
                }
                on_chunk(buf.clone());
            }
            if !stop_thread.load(Ordering::SeqCst) {
                let detail = if let Ok(mut guard) = child_handle_thread.lock() {
                    if let Some(mut child) = guard.take() {
                        let _ = child.kill();
                        let _ = child.wait();
                        String::new()
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                };
                on_error(format!("microphone capture stopped unexpectedly{}{}", if detail.is_empty() { "" } else { ": " }, detail));
            }
        });
        return Ok(CaptureHandle { stop, child: child_handle });
    }
    Err(if last_err.is_empty() {
        "no audio recorder found (install pipewire, pulseaudio or alsa-utils)".into()
    } else {
        last_err
    })
}

#[cfg(not(windows))]
pub fn start_playback(on_error: Box<dyn Fn(String) + Send>) -> Result<PlaybackHandle, String> {
    use std::process::{Command, Stdio};

    let candidates: Vec<(&str, Vec<&str>)> = vec![
        ("pw-play", vec!["--raw", "--format=s16", "--rate=16000", "--channels=1", "--latency=20ms", "-"]),
        ("paplay", vec!["--raw", "--format=s16le", "--rate=16000", "--channels=1"]),
        ("aplay", vec!["-f", "S16_LE", "-r", "16000", "-c", "1", "-t", "raw", "-q"]),
    ];
    let mut last_err = String::new();
    for (cmd, args) in candidates {
        if !which(cmd) {
            continue;
        }
        let child = match Command::new(cmd)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(e) => {
                last_err = format!("{cmd}: {e}");
                continue;
            }
        };
        let stop = Arc::new(AtomicBool::new(false));
        let handle = Arc::new(std::sync::Mutex::new(Some(child)));
        let handle_monitor = handle.clone();
        let stop_monitor = stop.clone();
        std::thread::spawn(move || {
            // Wait until playback stops or the process exits unexpectedly.
            loop {
                std::thread::sleep(std::time::Duration::from_millis(200));
                if stop_monitor.load(Ordering::SeqCst) {
                    break;
                }
                if let Ok(mut guard) = handle_monitor.lock() {
                    if let Some(child) = guard.as_mut() {
                        if let Ok(Some(_status)) = child.try_wait() {
                            if !stop_monitor.load(Ordering::SeqCst) {
                                on_error("audio playback stopped unexpectedly".into());
                            }
                            *guard = None;
                            break;
                        }
                    } else {
                        break;
                    }
                }
            }
        });
        return Ok(PlaybackHandle { stop, child: handle });
    }
    Err(if last_err.is_empty() {
        "no audio player found (install pipewire, pulseaudio or alsa-utils)".into()
    } else {
        last_err
    })
}

#[cfg(windows)]
pub fn start_capture<F>(on_chunk: F, on_error: Box<dyn Fn(String) + Send>) -> Result<CaptureHandle, String>
where
    F: Fn(Vec<u8>) + Send + 'static,
{
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::SampleFormat;
    use std::sync::mpsc;

    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let (tx, rx) = mpsc::channel::<Vec<f32>>();
    let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();

    std::thread::spawn(move || {
        let on_error = Arc::new(std::sync::Mutex::new(on_error));
        let report = {
            let on_error = on_error.clone();
            move |msg: String| {
                if let Ok(cb) = on_error.lock() {
                    cb(msg);
                }
            }
        };
        let host = cpal::default_host();
        let device = match host.default_input_device() {
            Some(d) => d,
            None => {
                let _ = ready_tx.send(Err("no microphone device found".into()));
                report("no microphone device found".into());
                return;
            }
        };
        let supported = match device.default_input_config() {
            Ok(c) => c,
            Err(e) => {
                let _ = ready_tx.send(Err(format!("microphone config: {e}")));
                report(format!("microphone config: {e}"));
                return;
            }
        };
        let sample_format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let in_rate = config.sample_rate.0;
        let channels = config.channels as usize;
        let _ = ready_tx.send(Ok(in_rate));
        let err_fn = {
            let report = report.clone();
            move |e| report(format!("microphone error: {e}"))
        };
        let tx2 = tx.clone();
        let stream_result = match sample_format {
            SampleFormat::F32 => device.build_input_stream(
                &config,
                move |data: &[f32], _| {
                    let mono: Vec<f32> = data
                        .chunks(channels.max(1))
                        .map(|c| c.iter().sum::<f32>() / c.len() as f32)
                        .collect();
                    let _ = tx2.send(mono);
                },
                err_fn,
                None,
            ),
            SampleFormat::I16 => device.build_input_stream(
                &config,
                move |data: &[i16], _| {
                    let mono: Vec<f32> = data
                        .chunks(channels.max(1))
                        .map(|c| c.iter().map(|s| *s as f32 / 32768.0).sum::<f32>() / c.len() as f32)
                        .collect();
                    let _ = tx2.send(mono);
                },
                err_fn,
                None,
            ),
            SampleFormat::U16 => device.build_input_stream(
                &config,
                move |data: &[u16], _| {
                    let mono: Vec<f32> = data
                        .chunks(channels.max(1))
                        .map(|c| {
                            c.iter()
                                .map(|s| (*s as f32 - 32768.0) / 32768.0)
                                .sum::<f32>()
                                / c.len() as f32
                        })
                        .collect();
                    let _ = tx2.send(mono);
                },
                err_fn,
                None,
            ),
            other => {
                report(format!("unsupported microphone sample format: {other:?}"));
                return;
            }
        };
        let stream = match stream_result {
            Ok(s) => s,
            Err(e) => {
                report(format!("cannot open microphone: {e}"));
                return;
            }
        };
        if let Err(e) = stream.play() {
            report(format!("cannot start microphone: {e}"));
            return;
        }
        let mut phase = 0.0f64;
        let step = SAMPLE_RATE as f64 / in_rate.max(1) as f64;
        let mut pcm: Vec<i16> = Vec::with_capacity(CHUNK_BYTES / 2);
        while !stop_thread.load(Ordering::SeqCst) {
            match rx.recv_timeout(std::time::Duration::from_millis(200)) {
                Ok(samples) => {
                    for s in samples {
                        phase += step;
                        while phase >= 1.0 {
                            phase -= 1.0;
                            pcm.push((s.clamp(-1.0, 1.0) * 32767.0) as i16);
                        }
                    }
                    while pcm.len() >= CHUNK_BYTES / 2 {
                        let chunk: Vec<i16> = pcm.drain(..CHUNK_BYTES / 2).collect();
                        let mut bytes = Vec::with_capacity(CHUNK_BYTES);
                        for sample in chunk {
                            bytes.extend_from_slice(&sample.to_le_bytes());
                        }
                        on_chunk(bytes);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        drop(stream);
    });

    match ready_rx.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(Ok(_rate)) => Ok(CaptureHandle { stop }),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("microphone start timed out".into()),
    }
}

#[cfg(windows)]
pub fn start_playback(on_error: Box<dyn Fn(String) + Send>) -> Result<PlaybackHandle, String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::collections::VecDeque;
    use std::sync::mpsc;

    let stop = Arc::new(AtomicBool::new(false));
    let queue: Arc<std::sync::Mutex<VecDeque<f32>>> = Arc::new(std::sync::Mutex::new(VecDeque::new()));
    let (ready_tx, ready_rx) = mpsc::channel::<Result<(usize, u32), String>>();
    let stop_thread = stop.clone();
    let queue_thread = queue.clone();

    std::thread::spawn(move || {
        let on_error = Arc::new(std::sync::Mutex::new(on_error));
        let report = {
            let on_error = on_error.clone();
            move |msg: String| {
                if let Ok(cb) = on_error.lock() {
                    cb(msg);
                }
            }
        };
        let host = cpal::default_host();
        let device = match host.default_output_device() {
            Some(d) => d,
            None => {
                let _ = ready_tx.send(Err("no speaker device found".into()));
                report("no speaker device found".into());
                return;
            }
        };
        let supported = match device.default_output_config() {
            Ok(c) => c,
            Err(e) => {
                let _ = ready_tx.send(Err(format!("speaker config: {e}")));
                report(format!("speaker config: {e}"));
                return;
            }
        };
        let config: cpal::StreamConfig = supported.into();
        let out_rate = config.sample_rate.0;
        let channels = config.channels as usize;
        let _ = ready_tx.send(Ok((channels, out_rate)));
        let err_fn = {
            let report = report.clone();
            move |e| report(format!("speaker error: {e}"))
        };
        let q = queue_thread.clone();
        let stream_result = device.build_output_stream(
            &config,
            move |data: &mut [f32], _| {
                let mut q = match q.lock() {
                    Ok(g) => g,
                    Err(_) => return,
                };
                for frame in data.chunks_mut(channels.max(1)) {
                    let sample = q.pop_front().unwrap_or(0.0);
                    for slot in frame.iter_mut() {
                        *slot = sample;
                    }
                }
            },
            err_fn,
            None,
        );
        let stream = match stream_result {
            Ok(s) => s,
            Err(e) => {
                report(format!("cannot open speaker: {e}"));
                return;
            }
        };
        if let Err(e) = stream.play() {
            report(format!("cannot start speaker: {e}"));
            return;
        }
        while !stop_thread.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        drop(stream);
    });

    let out_rate = match ready_rx.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(Ok((_ch, rate))) => rate,
        Ok(Err(e)) => return Err(e),
        Err(_) => return Err("speaker start timed out".into()),
    };
    Ok(PlaybackHandle { stop, queue, out_rate })
}
