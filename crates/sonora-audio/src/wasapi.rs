//! Windows WASAPI loopback capture of the default render endpoint.
//!
//! Loopback in shared mode captures everything the Windows audio engine mixes
//! for the default output device. No per-application hooks are needed. The
//! session is rebuilt on device changes/errors by the engine controller.

use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::core::GUID;
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator,
    AUDCLNT_SHAREMODE_SHARED, WAVEFORMATEX,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};

use crate::analyze::Analyzer;
use crate::{SessionEnd, Shared};
use sonora_core::{AudioFrame, AudioSource};

/// CLSID_MMDeviceEnumerator {BCDE0395-E52F-467C-8E3D-C4579291692E}.
/// Written out so the code is independent of windows-rs coclass constant style.
const CLSID_MM_DEVICE_ENUMERATOR: GUID = GUID {
    data1: 0xBCDE_0395,
    data2: 0xE52F,
    data3: 0x467C,
    data4: [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E],
};

/// AUDCLNT_STREAMFLAGS_LOOPBACK.
const STREAMFLAGS_LOOPBACK: u32 = 0x0002_0000;
/// AUDCLNT_BUFFERFLAGS_SILENT.
const BUFFER_FLAG_SILENT: u32 = 0x0000_0002;

/// Shared-mode endpoint buffer duration requested from WASAPI (50 ms, in 100 ns units).
const BUFFER_DURATION_HNS: i64 = 500_000;
/// Polling interval for loopback packets.
const POLL_INTERVAL: Duration = Duration::from_millis(4);
/// After this much idle time with no packets, feed silence at 10 ms steps.
const IDLE_AFTER: Duration = Duration::from_millis(40);
const IDLE_STEP: Duration = Duration::from_millis(10);
/// How often to compare the current default endpoint with the captured one.
const DEVICE_CHECK_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SampleFormat {
    F32,
    I16,
    I24Packed,
    I32,
}

#[derive(Clone, Copy, Debug)]
struct FormatInfo {
    format: SampleFormat,
    channels: usize,
    sample_rate: u32,
    block_align: usize,
    bytes_per_sample: usize,
}

/// Initialises COM in multithreaded mode for the capture thread.
struct ComGuard {
    needs_uninit: bool,
}

impl ComGuard {
    fn init() -> Result<Self, String> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Ok(Self { needs_uninit: true })
        } else if hr == RPC_E_CHANGED_MODE {
            // COM is already initialised on this thread with another model;
            // WASAPI still works and we must not call CoUninitialize for it.
            Ok(Self {
                needs_uninit: false,
            })
        } else {
            Err(format!(
                "COM initialisation failed: {}",
                windows::core::Error::from(hr)
            ))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.needs_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

/// Frees the CoTaskMem-allocated mix format returned by `GetMixFormat`.
struct MixFormatGuard(*mut WAVEFORMATEX);

impl Drop for MixFormatGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CoTaskMemFree(Some(self.0 as *const c_void)) };
        }
    }
}

/// Stops the audio client when the session ends for any reason.
struct RunningClient<'a>(&'a IAudioClient);

impl Drop for RunningClient<'_> {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Stop();
        }
    }
}

/// Parse the WAVEFORMATEX/WAVEFORMATEXTENSIBLE block returned by WASAPI.
/// Reads the extensible SubFormat GUID by offset (24 bytes into the struct)
/// so the check does not depend on union field names in windows-rs.
unsafe fn parse_mix_format(ptr: *const WAVEFORMATEX) -> Result<FormatInfo, String> {
    if ptr.is_null() {
        return Err("WASAPI returned a null mix format".into());
    }
    let base = &*ptr;
    let tag = base.wFormatTag as u32;
    let channels = base.nChannels as usize;
    let sample_rate = base.nSamplesPerSec;
    let block_align = base.nBlockAlign as usize;
    let bits = base.wBitsPerSample as usize;

    let is_float = match tag {
        3 => true,  // WAVE_FORMAT_IEEE_FLOAT
        1 => false, // WAVE_FORMAT_PCM
        0xFFFE => {
            // WAVE_FORMAT_EXTENSIBLE
            if (base.cbSize as usize) < 22 {
                return Err("truncated WAVE_FORMAT_EXTENSIBLE mix format".into());
            }
            let raw = ptr as *const u8;
            let mut data1_bytes = [0u8; 4];
            std::ptr::copy_nonoverlapping(raw.add(24), data1_bytes.as_mut_ptr(), 4);
            match u32::from_le_bytes(data1_bytes) {
                3 => true,  // KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
                1 => false, // KSDATAFORMAT_SUBTYPE_PCM
                other => return Err(format!("unsupported WASAPI subformat 0x{other:08x}")),
            }
        }
        other => return Err(format!("unsupported WAVE format tag 0x{other:04x}")),
    };

    let (format, bytes_per_sample) = if is_float {
        if bits == 32 {
            (SampleFormat::F32, 4usize)
        } else {
            return Err(format!("unsupported {bits}-bit float WASAPI mix format"));
        }
    } else {
        match bits {
            16 => (SampleFormat::I16, 2usize),
            24 => (SampleFormat::I24Packed, 3usize),
            32 => (SampleFormat::I32, 4usize),
            _ => return Err(format!("unsupported {bits}-bit PCM WASAPI mix format")),
        }
    };

    if channels == 0 || channels > 8 {
        return Err(format!("unsupported WASAPI channel count {channels}"));
    }
    if !(8_000..=384_000).contains(&sample_rate) {
        return Err(format!("unsupported WASAPI sample rate {sample_rate}"));
    }
    if block_align < channels * bytes_per_sample {
        return Err(format!(
            "invalid WASAPI block alignment {block_align} for {channels} x {bytes_per_sample} bytes"
        ));
    }

    Ok(FormatInfo {
        format,
        channels,
        sample_rate,
        block_align,
        bytes_per_sample,
    })
}

fn read_f32(bytes: &[u8], off: usize) -> f32 {
    match bytes.get(off..off + 4) {
        Some(b) => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        None => 0.0,
    }
}

fn read_i16(bytes: &[u8], off: usize) -> f32 {
    match bytes.get(off..off + 2) {
        Some(b) => i16::from_le_bytes([b[0], b[1]]) as f32 / 32_768.0,
        None => 0.0,
    }
}

fn read_i32(bytes: &[u8], off: usize) -> f32 {
    match bytes.get(off..off + 4) {
        Some(b) => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0,
        None => 0.0,
    }
}

fn read_i24(bytes: &[u8], off: usize) -> f32 {
    match bytes.get(off..off + 3) {
        Some(b) => {
            let raw = i32::from_le_bytes([b[0], b[1], b[2], 0]);
            // Sign-extend the 24-bit value in the 32-bit container.
            let signed = (raw << 8) >> 8;
            signed as f32 / 8_388_608.0
        }
        None => 0.0,
    }
}

/// Decode one interleaved packet and downmix all channels to mono.
fn decode_packet(bytes: &[u8], info: &FormatInfo, out: &mut Vec<f32>) {
    out.clear();
    let frames = bytes.len() / info.block_align;
    out.reserve(frames);
    let inv_channels = 1.0 / info.channels as f32;
    for frame in 0..frames {
        let base = frame * info.block_align;
        let mut sum = 0.0f32;
        for channel in 0..info.channels {
            let off = base + channel * info.bytes_per_sample;
            let sample = match info.format {
                SampleFormat::F32 => read_f32(bytes, off),
                SampleFormat::I16 => read_i16(bytes, off),
                SampleFormat::I24Packed => read_i24(bytes, off),
                SampleFormat::I32 => read_i32(bytes, off),
            };
            // Guard against NaN/Inf samples from broken drivers.
            if sample.is_finite() {
                sum += sample.clamp(-8.0, 8.0);
            }
        }
        out.push(sum * inv_channels);
    }
}

fn endpoint_id(device: &IMMDevice) -> Result<String, String> {
    let pw = unsafe { device.GetId() }.map_err(|e| format!("cannot read endpoint id: {e}"))?;
    if pw.is_null() {
        return Ok(String::new());
    }
    let id = unsafe { pw.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(pw.0 as *const c_void)) };
    Ok(id)
}

fn current_default_endpoint_id(enumerator: &IMMDeviceEnumerator) -> Option<String> {
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }.ok()?;
    endpoint_id(&device).ok()
}

/// Run one WASAPI loopback session until the engine stops, the source changes,
/// the default output device changes, or an error occurs.
pub(crate) fn run_session(shared: &Shared) -> SessionEnd {
    let _com = match ComGuard::init() {
        Ok(guard) => guard,
        Err(message) => return SessionEnd::Failed(message),
    };
    match session_body(shared) {
        Ok(end) => end,
        Err(message) => SessionEnd::Failed(message),
    }
}

fn session_body(shared: &Shared) -> Result<SessionEnd, String> {
    // All COM objects live inside this function and are dropped before the
    // caller's ComGuard calls CoUninitialize.
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&CLSID_MM_DEVICE_ENUMERATOR, None, CLSCTX_ALL) }
            .map_err(|e| format!("cannot create audio device enumerator: {e}"))?;
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
        .map_err(|e| format!("no default output device: {e}"))?;
    let device_id = endpoint_id(&device).unwrap_or_default();

    let client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }
        .map_err(|e| format!("cannot activate default output: {e}"))?;
    let format_ptr = unsafe { client.GetMixFormat() }
        .map_err(|e| format!("cannot read output mix format: {e}"))?;
    let format_guard = MixFormatGuard(format_ptr);
    let info = unsafe { parse_mix_format(format_guard.0) }?;

    unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            STREAMFLAGS_LOOPBACK,
            BUFFER_DURATION_HNS,
            0,
            format_guard.0,
            None,
        )
    }
    .map_err(|e| format!("cannot initialise WASAPI loopback: {e}"))?;

    let capture: IAudioCaptureClient = unsafe { client.GetService() }
        .map_err(|e| format!("cannot get loopback capture service: {e}"))?;
    unsafe { client.Start() }.map_err(|e| format!("cannot start loopback capture: {e}"))?;
    let _running = RunningClient(&client);

    let latency_ms = (BUFFER_DURATION_HNS as f32 / 10_000.0) + POLL_INTERVAL.as_secs_f32() * 1000.0;
    shared.set_system_ready(
        info.sample_rate,
        info.channels as u16,
        latency_ms,
        "Default audio output",
    );

    let mut analyzer = Analyzer::new(info.sample_rate as f32);
    let mut mono: Vec<f32> = Vec::new();
    let silent_step =
        vec![0.0f32; ((info.sample_rate as f32 * IDLE_STEP.as_secs_f32()).round() as usize).max(1)];
    let mut latest = AudioFrame::silent();

    let mut last_device_check = Instant::now();
    let mut idle_deadline = Instant::now() + IDLE_AFTER;

    loop {
        if shared.is_stopped() {
            return Ok(SessionEnd::Stopped);
        }
        let settings = shared.current_settings();
        if settings.source != AudioSource::System {
            return Ok(SessionEnd::SourceChanged);
        }

        // Detect default-device switches even if Windows does not invalidate our client.
        if last_device_check.elapsed() >= DEVICE_CHECK_INTERVAL {
            last_device_check = Instant::now();
            if !device_id.is_empty() {
                match current_default_endpoint_id(&enumerator) {
                    Some(current) if current != device_id => {
                        return Ok(SessionEnd::Reconnect(
                            "Default audio output changed; reconnecting.".into(),
                        ));
                    }
                    None => {
                        return Ok(SessionEnd::Reconnect(
                            "Default audio output is unavailable; waiting for a device.".into(),
                        ));
                    }
                    _ => {}
                }
            }
        }

        let mut received = false;
        loop {
            let packet_frames = unsafe { capture.GetNextPacketSize() }
                .map_err(|e| format!("loopback read failed: {e}"))?;
            if packet_frames == 0 {
                break;
            }

            let mut data: *mut u8 = std::ptr::null_mut();
            let mut frames: u32 = 0;
            let mut flags: u32 = 0;
            unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None) }
                .map_err(|e| format!("loopback GetBuffer failed: {e}"))?;

            if frames > 0 {
                let silent = flags & BUFFER_FLAG_SILENT != 0;
                if silent || data.is_null() {
                    mono.clear();
                    mono.resize(frames as usize, 0.0);
                } else {
                    let byte_len = frames as usize * info.block_align;
                    // SAFETY: WASAPI guarantees `frames * block_align` readable bytes
                    // in the buffer until ReleaseBuffer.
                    let bytes = unsafe { std::slice::from_raw_parts(data, byte_len) };
                    decode_packet(bytes, &info, &mut mono);
                }
                unsafe { capture.ReleaseBuffer(frames) }
                    .map_err(|e| format!("loopback ReleaseBuffer failed: {e}"))?;
                latest = analyzer.push_samples(&mono, &settings);
                received = true;
            } else {
                unsafe { capture.ReleaseBuffer(0) }
                    .map_err(|e| format!("loopback ReleaseBuffer failed: {e}"))?;
            }
        }

        let now = Instant::now();
        if received {
            idle_deadline = now + IDLE_AFTER;
            shared.publish_system(&latest);
        } else if now >= idle_deadline {
            // Nothing is playing: loopback delivers no packets while the endpoint is
            // idle, so feed timed zeros to let envelopes decay and time advance.
            let mut remaining = silent_step.len();
            while remaining > 0 {
                let n = remaining.min(silent_step.len());
                latest = analyzer.push_samples(&silent_step[..n], &settings);
                remaining -= n;
            }
            shared.publish_system(&latest);
            idle_deadline = now + IDLE_STEP;
        }

        std::thread::sleep(POLL_INTERVAL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_float_stereo_to_mono() {
        let info = FormatInfo {
            format: SampleFormat::F32,
            channels: 2,
            sample_rate: 48_000,
            block_align: 8,
            bytes_per_sample: 4,
        };
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&0.5f32.to_le_bytes());
        bytes.extend_from_slice(&(-0.5f32).to_le_bytes());
        bytes.extend_from_slice(&1.0f32.to_le_bytes());
        bytes.extend_from_slice(&1.0f32.to_le_bytes());
        let mut out = Vec::new();
        decode_packet(&bytes, &info, &mut out);
        assert_eq!(out, vec![0.0, 1.0]);
    }

    #[test]
    fn decodes_pcm_formats() {
        let mut out = Vec::new();
        let i16_info = FormatInfo {
            format: SampleFormat::I16,
            channels: 1,
            sample_rate: 48_000,
            block_align: 2,
            bytes_per_sample: 2,
        };
        decode_packet(&(-16_384i16).to_le_bytes(), &i16_info, &mut out);
        assert!((out[0] + 0.5).abs() < 1e-4);

        let i24_info = FormatInfo {
            format: SampleFormat::I24Packed,
            channels: 1,
            sample_rate: 48_000,
            block_align: 3,
            bytes_per_sample: 3,
        };
        decode_packet(&[0x00, 0x00, 0x40], &i24_info, &mut out); // +0.5
        assert!((out[0] - 0.5).abs() < 1e-4);
        decode_packet(&[0x00, 0x00, 0xC0], &i24_info, &mut out); // -0.5
        assert!((out[0] + 0.5).abs() < 1e-4);

        let i32_info = FormatInfo {
            format: SampleFormat::I32,
            channels: 1,
            sample_rate: 48_000,
            block_align: 4,
            bytes_per_sample: 4,
        };
        decode_packet(&0x4000_0000i32.to_le_bytes(), &i32_info, &mut out);
        assert!((out[0] - 0.5).abs() < 1e-4);
    }

    #[test]
    fn rejects_unsupported_formats() {
        let raw = WAVEFORMATEX {
            wFormatTag: 0x0055, // MP3 — not a valid shared-mode mix format
            nChannels: 2,
            nSamplesPerSec: 48_000,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            ..Default::default()
        };
        let err = unsafe { parse_mix_format(&raw) }.unwrap_err();
        assert!(err.contains("unsupported WAVE format tag"));
    }

    #[test]
    fn parses_float_mix_format() {
        let raw = WAVEFORMATEX {
            wFormatTag: 3,
            nChannels: 2,
            nSamplesPerSec: 48_000,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            ..Default::default()
        };
        let info = unsafe { parse_mix_format(&raw) }.unwrap();
        assert_eq!(info.format, SampleFormat::F32);
        assert_eq!(info.channels, 2);
        assert_eq!(info.sample_rate, 48_000);
    }
}
