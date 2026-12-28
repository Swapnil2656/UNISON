//! Low-latency Opus audio compression (48 kHz stereo, 20 ms frames).
//!
//! Uses direct FFI to `libopus` when detected at build time (`cfg(has_opus)`),
//! linking statically when `libopus.a` is present so macOS bundles stay
//! self-contained. On systems built without `libopus`, `opus_available()`
//! returns `false` and sessions continue seamlessly with uncompressed PCM.

/// True when this build linked against `libopus`
pub fn opus_available() -> bool {
    cfg!(has_opus)
}

#[cfg(has_opus)]
mod imp {
    use anyhow::{bail, Result};
    use std::ffi::c_void;
    use std::ptr::NonNull;

    const OPUS_OK: i32 = 0;
    const OPUS_APPLICATION_AUDIO: i32 = 2049;
    const OPUS_SET_BITRATE_REQUEST: i32 = 4002;
    const MAX_PACKET_BYTES: usize = 4000;

    extern "C" {
        fn opus_encoder_create(fs: i32, channels: i32, application: i32, error: *mut i32) -> *mut c_void;
        fn opus_encoder_ctl(st: *mut c_void, request: i32, ...) -> i32;
        fn opus_encode_float(
            st: *mut c_void,
            pcm: *const f32,
            frame_size: i32,
            data: *mut u8,
            max_data_bytes: i32,
        ) -> i32;
        fn opus_encoder_destroy(st: *mut c_void);

        fn opus_decoder_create(fs: i32, channels: i32, error: *mut i32) -> *mut c_void;
        fn opus_decode_float(
            st: *mut c_void,
            data: *const u8,
            len: i32,
            pcm: *mut f32,
            frame_size: i32,
            decode_fec: i32,
        ) -> i32;
        fn opus_decoder_destroy(st: *mut c_void);
    }

    pub struct OpusEncoder {
        raw: NonNull<c_void>,
        channels: usize,
    }

    // SAFETY: libopus encoder instances own no global mutable state and may be
    // moved across threads (not shared concurrently without external sync).
    unsafe impl Send for OpusEncoder {}

    impl OpusEncoder {
        pub fn new(sample_rate: u32, channels: u16, bitrate_bps: u32) -> Result<Self> {
            let mut err = 0i32;
            let raw = unsafe {
                opus_encoder_create(
                    sample_rate as i32,
                    channels as i32,
                    OPUS_APPLICATION_AUDIO,
                    &mut err,
                )
            };
            let raw = NonNull::new(raw)
                .filter(|_| err == OPUS_OK)
                .ok_or_else(|| anyhow::anyhow!("opus_encoder_create failed (error {err})"))?;
            let enc = Self {
                raw,
                channels: channels.max(1) as usize,
            };
            enc.set_bitrate(bitrate_bps)?;
            Ok(enc)
        }

        pub fn set_bitrate(&self, bitrate_bps: u32) -> Result<()> {
            let clamped = bitrate_bps.clamp(32_000, 510_000) as i32;
            let status = unsafe { opus_encoder_ctl(self.raw.as_ptr(), OPUS_SET_BITRATE_REQUEST, clamped) };
            if status != OPUS_OK {
                bail!("opus_encoder_ctl(SET_BITRATE) failed (error {status})");
            }
            Ok(())
        }

        pub fn encode(&mut self, pcm: &[f32]) -> Result<Vec<u8>> {
            let frame_size = pcm.len() / self.channels;
            let mut out = vec![0u8; MAX_PACKET_BYTES];
            let written = unsafe {
                opus_encode_float(
                    self.raw.as_ptr(),
                    pcm.as_ptr(),
                    frame_size as i32,
                    out.as_mut_ptr(),
                    out.len() as i32,
                )
            };
            if written < 0 {
                bail!("opus_encode_float failed (error {written})");
            }
            out.truncate(written as usize);
            Ok(out)
        }
    }

    impl Drop for OpusEncoder {
        fn drop(&mut self) {
            unsafe { opus_encoder_destroy(self.raw.as_ptr()) };
        }
    }

    pub struct OpusDecoder {
        raw: NonNull<c_void>,
        channels: usize,
    }

    // SAFETY: libopus decoder instances own no global mutable state.
    unsafe impl Send for OpusDecoder {}

    impl OpusDecoder {
        pub fn new(sample_rate: u32, channels: u16) -> Result<Self> {
            let mut err = 0i32;
            let raw = unsafe { opus_decoder_create(sample_rate as i32, channels as i32, &mut err) };
            let raw = NonNull::new(raw)
                .filter(|_| err == OPUS_OK)
                .ok_or_else(|| anyhow::anyhow!("opus_decoder_create failed (error {err})"))?;
            Ok(Self {
                raw,
                channels: channels.max(1) as usize,
            })
        }

        pub fn decode(&mut self, packet: &[u8], frame_size: usize) -> Result<Vec<f32>> {
            let mut pcm = vec![0.0f32; frame_size * self.channels];
            let decoded_frames = unsafe {
                opus_decode_float(
                    self.raw.as_ptr(),
                    packet.as_ptr(),
                    packet.len() as i32,
                    pcm.as_mut_ptr(),
                    frame_size as i32,
                    0,
                )
            };
            if decoded_frames < 0 {
                bail!("opus_decode_float failed (error {decoded_frames})");
            }
            pcm.truncate(decoded_frames as usize * self.channels);
            Ok(pcm)
        }
    }

    impl Drop for OpusDecoder {
        fn drop(&mut self) {
            unsafe { opus_decoder_destroy(self.raw.as_ptr()) };
        }
    }
}

#[cfg(not(has_opus))]
mod imp {
    use anyhow::{bail, Result};

    pub struct OpusEncoder;
    impl OpusEncoder {
        pub fn new(_sample_rate: u32, _channels: u16, _bitrate_bps: u32) -> Result<Self> {
            bail!("Opus support was not compiled into this build (libopus not found).")
        }
        pub fn set_bitrate(&self, _bitrate_bps: u32) -> Result<()> {
            bail!("Opus support was not compiled into this build.")
        }
        pub fn encode(&mut self, _pcm: &[f32]) -> Result<Vec<u8>> {
            bail!("Opus support was not compiled into this build.")
        }
    }

    pub struct OpusDecoder;
    impl OpusDecoder {
        pub fn new(_sample_rate: u32, _channels: u16) -> Result<Self> {
            bail!("Opus support was not compiled into this build (libopus not found).")
        }
        pub fn decode(&mut self, _packet: &[u8], _frame_size: usize) -> Result<Vec<f32>> {
            bail!("Opus support was not compiled into this build.")
        }
    }
}

pub use imp::{OpusDecoder, OpusEncoder};

#[cfg(all(test, has_opus))]
mod tests {
    use super::*;

    #[test]
    fn opus_compresses_and_roundtrips_20ms_stereo_frame() {
        assert!(opus_available());
        let mut enc = OpusEncoder::new(48_000, 2, 192_000).unwrap();
        let mut dec = OpusDecoder::new(48_000, 2).unwrap();

        let frames = 960usize;
        let mut pcm = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let s = 0.4 * (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin();
            pcm.push(s);
            pcm.push(-s);
        }

        let compressed = enc.encode(&pcm).unwrap();
        // Raw PCM is 960 * 2 * 4 = 7680 bytes; Opus at 192 kbps should be < 1000 bytes!
        assert!(
            compressed.len() < 1000,
            "expected strong compression, got {} bytes",
            compressed.len()
        );

        let decoded = dec.decode(&compressed, frames).unwrap();
        assert_eq!(decoded.len(), pcm.len());
        let energy: f32 = decoded.iter().map(|s| s * s).sum();
        assert!(energy > 1.0, "decoded signal should carry audible energy, got {energy}");
    }
}
