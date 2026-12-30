//! Protocol serialization and deserialization (codec)
//!
//! Handles reading and writing protocol messages to/from byte streams.

use std::io::{Read, Write, Cursor};
use byteorder::{LittleEndian, ReadBytesExt, WriteBytesExt};

use crate::{
    MAGIC, PROTOCOL_VERSION, MAX_PAYLOAD_SIZE, HEADER_SIZE,
    error::ProtocolError,
    messages::*,
};

/// Encode a Message into bytes
pub fn encode(msg: &Message) -> Result<Vec<u8>, ProtocolError> {
    let payload = encode_payload(msg)?;
    let payload_len = payload.len() as u32;

    if payload_len > MAX_PAYLOAD_SIZE {
        return Err(ProtocolError::PayloadTooLarge {
            size: payload_len,
            max: MAX_PAYLOAD_SIZE,
        });
    }

    let mut buf = Vec::with_capacity(HEADER_SIZE + payload.len());

    // Header
    buf.write_all(&MAGIC)?;
    buf.write_u8(PROTOCOL_VERSION)?;
    buf.write_u8(msg.msg_type() as u8)?;
    buf.write_u32::<LittleEndian>(payload_len)?;

    // Payload
    buf.write_all(&payload)?;

    Ok(buf)
}

/// Decode a Message from a byte buffer.
/// Returns the message and the number of bytes consumed.
pub fn decode(buf: &[u8]) -> Result<(Message, usize), ProtocolError> {
    if buf.len() < HEADER_SIZE {
        return Err(ProtocolError::IncompleteMessage {
            expected: HEADER_SIZE,
            actual: buf.len(),
        });
    }

    let mut cursor = Cursor::new(buf);

    // Read header
    let mut magic = [0u8; 2];
    cursor.read_exact(&mut magic)?;
    if magic != MAGIC {
        return Err(ProtocolError::InvalidMagic);
    }

    let version = cursor.read_u8()?;
    if version != PROTOCOL_VERSION {
        return Err(ProtocolError::UnsupportedVersion(version));
    }

    let type_id = cursor.read_u8()?;
    let msg_type = MessageType::from_u8(type_id)
        .ok_or(ProtocolError::UnknownMessageType(type_id))?;

    let payload_len = cursor.read_u32::<LittleEndian>()?;
    if payload_len > MAX_PAYLOAD_SIZE {
        return Err(ProtocolError::PayloadTooLarge {
            size: payload_len,
            max: MAX_PAYLOAD_SIZE,
        });
    }

    let total_len = HEADER_SIZE + payload_len as usize;
    if buf.len() < total_len {
        return Err(ProtocolError::IncompleteMessage {
            expected: total_len,
            actual: buf.len(),
        });
    }

    let payload = &buf[HEADER_SIZE..total_len];
    let message = decode_payload(msg_type, payload)?;

    Ok((message, total_len))
}

fn encode_payload(msg: &Message) -> Result<Vec<u8>, ProtocolError> {
    let mut buf = Vec::new();

    match msg {
        Message::Hello(hello) => {
            buf.write_all(hello.device_id.as_bytes())?;
            write_short_str(&mut buf, &hello.device_name)?;
            buf.write_u8(hello.platform as u8)?;
            write_short_str(&mut buf, &hello.join_code)?;
        }
        Message::Welcome(welcome) => {
            buf.write_all(welcome.session_id.as_bytes())?;
            buf.write_u32::<LittleEndian>(welcome.sample_rate)?;
            buf.write_u16::<LittleEndian>(welcome.channels)?;
            buf.write_u8(welcome.codec as u8)?;
        }
        Message::SyncRequest(req) => {
            buf.write_u64::<LittleEndian>(req.client_send_time)?;
        }
        Message::SyncResponse(resp) => {
            buf.write_u64::<LittleEndian>(resp.client_send_time)?;
            buf.write_u64::<LittleEndian>(resp.host_recv_time)?;
            buf.write_u64::<LittleEndian>(resp.host_send_time)?;
        }
        Message::StreamInfo(info) => {
            let json = serde_json::to_vec(info)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            buf.write_all(&json)?;
        }
        Message::AudioData(packet) => {
            buf.write_u32::<LittleEndian>(packet.stream_id)?;
            buf.write_u32::<LittleEndian>(packet.sequence)?;
            buf.write_u64::<LittleEndian>(packet.timestamp)?;
            let sample_bytes = packet.samples.len() as u32 * 4;
            buf.write_u32::<LittleEndian>(sample_bytes)?;
            for &sample in &packet.samples {
                buf.write_f32::<LittleEndian>(sample)?;
            }
        }
        Message::AudioOpus(packet) => {
            buf.write_u32::<LittleEndian>(packet.stream_id)?;
            buf.write_u32::<LittleEndian>(packet.sequence)?;
            buf.write_u64::<LittleEndian>(packet.timestamp)?;
            buf.write_u32::<LittleEndian>(packet.data.len() as u32)?;
            buf.write_all(&packet.data)?;
        }
        Message::Play | Message::Pause | Message::Stop | Message::Disconnect => {
            // No payload
        }
        Message::Seek(seek) => {
            buf.write_u64::<LittleEndian>(seek.position)?;
        }
        Message::Volume(vol) => {
            buf.write_f32::<LittleEndian>(vol.volume)?;
        }
        Message::SpeakerSettings(s) => {
            buf.write_f32::<LittleEndian>(s.volume)?;
            buf.write_u8(s.muted as u8)?;
            buf.write_u8(s.channel_mode as u8)?;
            buf.write_f32::<LittleEndian>(s.delay_ms)?;
            buf.write_u8(s.phase_inverted as u8)?;
            buf.write_f32::<LittleEndian>(s.balance)?;
        }
        Message::TestTone(tone) => {
            buf.write_f32::<LittleEndian>(tone.frequency_hz)?;
            buf.write_u32::<LittleEndian>(tone.duration_ms)?;
        }
        Message::SpeakerReport(r) => {
            buf.write_u8(r.synced as u8)?;
            buf.write_f32::<LittleEndian>(r.clock_offset_ms)?;
            buf.write_f32::<LittleEndian>(r.rtt_ms)?;
            buf.write_f32::<LittleEndian>(r.drift_ms_per_s)?;
            buf.write_f32::<LittleEndian>(r.buffer_ms)?;
            buf.write_f32::<LittleEndian>(r.output_latency_ms)?;
            buf.write_u64::<LittleEndian>(r.packets_received)?;
            buf.write_u64::<LittleEndian>(r.packets_dropped)?;
        }
        Message::Heartbeat(hb) => {
            buf.write_u64::<LittleEndian>(hb.timestamp)?;
        }
        Message::QueueState(q) => {
            let json = serde_json::to_vec(q)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            buf.write_all(&json)?;
        }
        Message::QueueAddMusic(m) => {
            let json = serde_json::to_vec(m)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            buf.write_all(&json)?;
        }
        Message::NowPlaying(np) => {
            let json = serde_json::to_vec(np)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            buf.write_all(&json)?;
        }
        Message::RemoteControl(cmd) => {
            let json = serde_json::to_vec(cmd)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            buf.write_all(&json)?;
        }
        Message::QueueRemove(r) => {
            let json = serde_json::to_vec(r)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            buf.write_all(&json)?;
        }
        Message::QueueMove(m) => {
            let json = serde_json::to_vec(m)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            buf.write_all(&json)?;
        }
        Message::QueueAction(cmd) => {
            let json = serde_json::to_vec(cmd)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            buf.write_all(&json)?;
        }
        Message::TrackUploadStart(s) => {
            let json = serde_json::to_vec(s)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            buf.write_all(&json)?;
        }
        Message::TrackUploadChunk(chunk) => {
            write_short_str(&mut buf, &chunk.upload_id)?;
            buf.write_u32::<LittleEndian>(chunk.data.len() as u32)?;
            buf.write_all(&chunk.data)?;
        }
        Message::TrackUploadEnd(e) => {
            let json = serde_json::to_vec(e)
                .map_err(|err| ProtocolError::InvalidPayload(err.to_string()))?;
            buf.write_all(&json)?;
        }
        Message::TrackUploadError(e) => {
            let json = serde_json::to_vec(e)
                .map_err(|err| ProtocolError::InvalidPayload(err.to_string()))?;
            buf.write_all(&json)?;
        }
        Message::KeyExchange(pub_key) => {
            buf.write_all(pub_key)?;
        }
        Message::EncryptedFrame(sealed) => {
            buf.write_all(sealed)?;
        }
        Message::Error(err) => {
            buf.write_u8(err.code)?;
            let mut end = err.message.len().min(u16::MAX as usize);
            while !err.message.is_char_boundary(end) {
                end -= 1;
            }
            buf.write_u16::<LittleEndian>(end as u16)?;
            buf.write_all(&err.message.as_bytes()[..end])?;
        }
    }

    Ok(buf)
}

/// Write a string prefixed with a one-byte length. Longer strings are cut at
/// the last character boundary that fits in 255 bytes.
fn write_short_str(buf: &mut Vec<u8>, s: &str) -> Result<(), ProtocolError> {
    let mut end = s.len().min(u8::MAX as usize);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    buf.write_u8(end as u8)?;
    buf.write_all(&s.as_bytes()[..end])?;
    Ok(())
}

fn read_short_str(cursor: &mut Cursor<&[u8]>) -> Result<String, ProtocolError> {
    let len = cursor.read_u8()? as usize;
    let mut bytes = vec![0u8; len];
    cursor.read_exact(&mut bytes)?;
    String::from_utf8(bytes).map_err(|e| ProtocolError::InvalidPayload(e.to_string()))
}

fn decode_payload(msg_type: MessageType, payload: &[u8]) -> Result<Message, ProtocolError> {
    let mut cursor = Cursor::new(payload);

    match msg_type {
        MessageType::Hello => {
            let mut uuid_bytes = [0u8; 16];
            cursor.read_exact(&mut uuid_bytes)?;
            let device_id = uuid::Uuid::from_bytes(uuid_bytes);

            let device_name = read_short_str(&mut cursor)?;

            let platform = Platform::from_u8(cursor.read_u8()?)
                .ok_or_else(|| ProtocolError::InvalidPayload("invalid platform".into()))?;

            let join_code = read_short_str(&mut cursor)?;

            Ok(Message::Hello(HelloMessage {
                device_id,
                device_name,
                platform,
                join_code,
            }))
        }
        MessageType::Welcome => {
            let mut uuid_bytes = [0u8; 16];
            cursor.read_exact(&mut uuid_bytes)?;
            let session_id = uuid::Uuid::from_bytes(uuid_bytes);

            let sample_rate = cursor.read_u32::<LittleEndian>()?;
            let channels = cursor.read_u16::<LittleEndian>()?;
            let codec = Codec::from_u8(cursor.read_u8()?)
                .ok_or_else(|| ProtocolError::InvalidPayload("invalid codec".into()))?;

            Ok(Message::Welcome(WelcomeMessage {
                session_id,
                sample_rate,
                channels,
                codec,
            }))
        }
        MessageType::SyncRequest => {
            let client_send_time = cursor.read_u64::<LittleEndian>()?;
            Ok(Message::SyncRequest(SyncRequest { client_send_time }))
        }
        MessageType::SyncResponse => {
            let client_send_time = cursor.read_u64::<LittleEndian>()?;
            let host_recv_time = cursor.read_u64::<LittleEndian>()?;
            let host_send_time = cursor.read_u64::<LittleEndian>()?;
            Ok(Message::SyncResponse(SyncResponse { client_send_time, host_recv_time, host_send_time }))
        }
        MessageType::StreamInfo => {
            let info: StreamInfo = serde_json::from_slice(payload)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            Ok(Message::StreamInfo(info))
        }
        MessageType::AudioData => {
            let stream_id = cursor.read_u32::<LittleEndian>()?;
            let sequence = cursor.read_u32::<LittleEndian>()?;
            let timestamp = cursor.read_u64::<LittleEndian>()?;
            let sample_bytes = cursor.read_u32::<LittleEndian>()? as usize;
            if sample_bytes % 4 != 0 {
                return Err(ProtocolError::InvalidPayload(
                    "sample_bytes must be a multiple of 4".into(),
                ));
            }
            let remaining = payload.len().saturating_sub(cursor.position() as usize);
            if sample_bytes > remaining {
                return Err(ProtocolError::InvalidPayload(format!(
                    "declared {sample_bytes} sample bytes, only {remaining} bytes available"
                )));
            }
            let num_samples = sample_bytes / 4;

            let mut samples = Vec::with_capacity(num_samples);
            for _ in 0..num_samples {
                samples.push(cursor.read_f32::<LittleEndian>()?);
            }

            Ok(Message::AudioData(AudioPacket {
                stream_id,
                sequence,
                timestamp,
                samples,
            }))
        }
        MessageType::AudioOpus => {
            let stream_id = cursor.read_u32::<LittleEndian>()?;
            let sequence = cursor.read_u32::<LittleEndian>()?;
            let timestamp = cursor.read_u64::<LittleEndian>()?;
            let data_len = cursor.read_u32::<LittleEndian>()? as usize;
            let remaining = payload.len().saturating_sub(cursor.position() as usize);
            if data_len > remaining {
                return Err(ProtocolError::InvalidPayload(format!(
                    "declared {data_len} opus bytes, only {remaining} bytes available"
                )));
            }
            let mut data = vec![0u8; data_len];
            cursor.read_exact(&mut data)?;
            Ok(Message::AudioOpus(OpusPacket {
                stream_id,
                sequence,
                timestamp,
                data,
            }))
        }
        MessageType::Play => Ok(Message::Play),
        MessageType::Pause => Ok(Message::Pause),
        MessageType::Stop => Ok(Message::Stop),
        MessageType::Disconnect => Ok(Message::Disconnect),
        MessageType::Seek => {
            let position = cursor.read_u64::<LittleEndian>()?;
            Ok(Message::Seek(SeekMessage { position }))
        }
        MessageType::SpeakerSettings => {
            let volume = cursor.read_f32::<LittleEndian>()?;
            let muted = cursor.read_u8()? != 0;
            let channel_mode = ChannelMode::from_u8(cursor.read_u8()?)
                .ok_or_else(|| ProtocolError::InvalidPayload("invalid channel mode".into()))?;
            let delay_ms = cursor.read_f32::<LittleEndian>()?;
            let phase_inverted = cursor.read_u8()? != 0;
            let balance = cursor.read_f32::<LittleEndian>()?;
            Ok(Message::SpeakerSettings(SpeakerSettings {
                volume,
                muted,
                channel_mode,
                delay_ms,
                phase_inverted,
                balance,
            }))
        }
        MessageType::TestTone => {
            let frequency_hz = cursor.read_f32::<LittleEndian>()?;
            let duration_ms = cursor.read_u32::<LittleEndian>()?;
            Ok(Message::TestTone(TestTone { frequency_hz, duration_ms }))
        }
        MessageType::SpeakerReport => Ok(Message::SpeakerReport(SpeakerReport {
            synced: cursor.read_u8()? != 0,
            clock_offset_ms: cursor.read_f32::<LittleEndian>()?,
            rtt_ms: cursor.read_f32::<LittleEndian>()?,
            drift_ms_per_s: cursor.read_f32::<LittleEndian>()?,
            buffer_ms: cursor.read_f32::<LittleEndian>()?,
            output_latency_ms: cursor.read_f32::<LittleEndian>()?,
            packets_received: cursor.read_u64::<LittleEndian>()?,
            packets_dropped: cursor.read_u64::<LittleEndian>()?,
        })),
        MessageType::Volume => {
            let volume = cursor.read_f32::<LittleEndian>()?;
            Ok(Message::Volume(VolumeMessage { volume }))
        }
        MessageType::Heartbeat => {
            let timestamp = cursor.read_u64::<LittleEndian>()?;
            Ok(Message::Heartbeat(HeartbeatMessage { timestamp }))
        }
        MessageType::QueueState => {
            let q: QueueSnapshot = serde_json::from_slice(payload)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            Ok(Message::QueueState(q))
        }
        MessageType::QueueAddMusic => {
            let m: QueueAddMusicMessage = serde_json::from_slice(payload)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            Ok(Message::QueueAddMusic(m))
        }
        MessageType::NowPlaying => {
            let np: NowPlayingInfo = serde_json::from_slice(payload)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            Ok(Message::NowPlaying(np))
        }
        MessageType::RemoteControl => {
            let cmd: RemoteControlCommand = serde_json::from_slice(payload)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            Ok(Message::RemoteControl(cmd))
        }
        MessageType::QueueRemove => {
            let r: QueueRemoveMessage = serde_json::from_slice(payload)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            Ok(Message::QueueRemove(r))
        }
        MessageType::QueueMove => {
            let m: QueueMoveMessage = serde_json::from_slice(payload)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            Ok(Message::QueueMove(m))
        }
        MessageType::QueueAction => {
            let cmd: QueueCommand = serde_json::from_slice(payload)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            Ok(Message::QueueAction(cmd))
        }
        MessageType::TrackUploadStart => {
            let s: TrackUploadStart = serde_json::from_slice(payload)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            Ok(Message::TrackUploadStart(s))
        }
        MessageType::TrackUploadChunk => {
            let upload_id = read_short_str(&mut cursor)?;
            let data_len = cursor.read_u32::<LittleEndian>()? as usize;
            let remaining = payload.len().saturating_sub(cursor.position() as usize);
            if data_len > remaining {
                return Err(ProtocolError::InvalidPayload(format!(
                    "declared {data_len} upload bytes, only {remaining} bytes available"
                )));
            }
            let mut data = vec![0u8; data_len];
            cursor.read_exact(&mut data)?;
            Ok(Message::TrackUploadChunk(TrackUploadChunk { upload_id, data }))
        }
        MessageType::TrackUploadEnd => {
            let e: TrackUploadEnd = serde_json::from_slice(payload)
                .map_err(|err| ProtocolError::InvalidPayload(err.to_string()))?;
            Ok(Message::TrackUploadEnd(e))
        }
        MessageType::TrackUploadError => {
            let e: TrackUploadError = serde_json::from_slice(payload)
                .map_err(|err| ProtocolError::InvalidPayload(err.to_string()))?;
            Ok(Message::TrackUploadError(e))
        }
        MessageType::KeyExchange => {
            if payload.len() != 32 {
                return Err(ProtocolError::InvalidPayload(format!(
                    "expected 32-byte public key, got {}",
                    payload.len()
                )));
            }
            let mut key = [0u8; 32];
            key.copy_from_slice(payload);
            Ok(Message::KeyExchange(key))
        }
        MessageType::EncryptedFrame => Ok(Message::EncryptedFrame(payload.to_vec())),
        MessageType::Error => {
            let code = cursor.read_u8()?;
            let msg_len = cursor.read_u16::<LittleEndian>()? as usize;
            let remaining = payload.len().saturating_sub(cursor.position() as usize);
            if msg_len > remaining {
                return Err(ProtocolError::InvalidPayload(format!(
                    "declared {msg_len} error message bytes, only {remaining} bytes available"
                )));
            }
            let mut msg_bytes = vec![0u8; msg_len];
            cursor.read_exact(&mut msg_bytes)?;
            let message = String::from_utf8(msg_bytes)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;
            Ok(Message::Error(ErrorMessage { code, message }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_roundtrip_hello() {
        let msg = Message::Hello(HelloMessage {
            device_id: uuid::Uuid::new_v4(),
            device_name: "TestMac".to_string(),
            platform: Platform::MacOS,
            join_code: "48213".to_string(),
        });

        let encoded = encode(&msg).unwrap();
        let (decoded, consumed) = decode(&encoded).unwrap();
        assert_eq!(consumed, encoded.len());

        match decoded {
            Message::Hello(hello) => {
                assert_eq!(hello.device_name, "TestMac");
                assert_eq!(hello.platform, Platform::MacOS);
                assert_eq!(hello.join_code, "48213");
            }
            _ => panic!("Expected Hello message"),
        }
    }

    #[test]
    fn test_roundtrip_audio_data() {
        let samples: Vec<f32> = (0..1920).map(|i| (i as f32) / 1920.0).collect();
        let msg = Message::AudioData(AudioPacket {
            stream_id: 1,
            sequence: 42,
            timestamp: 1_000_000_000, // 1 second in nanos
            samples: samples.clone(),
        });

        let encoded = encode(&msg).unwrap();
        let (decoded, consumed) = decode(&encoded).unwrap();
        assert_eq!(consumed, encoded.len());

        match decoded {
            Message::AudioData(packet) => {
                assert_eq!(packet.stream_id, 1);
                assert_eq!(packet.sequence, 42);
                assert_eq!(packet.timestamp, 1_000_000_000);
                assert_eq!(packet.samples.len(), 1920);
                assert!((packet.samples[0] - 0.0).abs() < f32::EPSILON);
            }
            _ => panic!("Expected AudioData message"),
        }
    }

    #[test]
    fn test_roundtrip_sync_request() {
        let msg = Message::SyncRequest(SyncRequest {
            client_send_time: 123456789,
        });

        let encoded = encode(&msg).unwrap();
        let (decoded, _) = decode(&encoded).unwrap();

        match decoded {
            Message::SyncRequest(req) => {
                assert_eq!(req.client_send_time, 123456789);
            }
            _ => panic!("Expected SyncRequest"),
        }
    }

    #[test]
    fn test_roundtrip_sync_response() {
        let msg = Message::SyncResponse(SyncResponse {
            client_send_time: 100,
            host_recv_time: 200,
            host_send_time: 300,
        });

        let encoded = encode(&msg).unwrap();
        let (decoded, _) = decode(&encoded).unwrap();

        match decoded {
            Message::SyncResponse(resp) => {
                assert_eq!(resp.client_send_time, 100);
                assert_eq!(resp.host_recv_time, 200);
                assert_eq!(resp.host_send_time, 300);
            }
            _ => panic!("Expected SyncResponse"),
        }
    }

    #[test]
    fn test_long_device_name_is_truncated_not_corrupted() {
        let msg = Message::Hello(HelloMessage {
            device_id: uuid::Uuid::new_v4(),
            device_name: "é".repeat(200), // 400 bytes, more than fits in one length byte
            platform: Platform::MacOS,
            join_code: "48213".to_string(),
        });

        let encoded = encode(&msg).unwrap();
        let (decoded, consumed) = decode(&encoded).unwrap();
        assert_eq!(consumed, encoded.len());

        match decoded {
            Message::Hello(hello) => {
                assert_eq!(hello.device_name, "é".repeat(127));
                assert_eq!(hello.join_code, "48213");
            }
            _ => panic!("Expected Hello message"),
        }
    }

    #[test]
    fn test_invalid_magic() {
        let buf = [0x00, 0x00, PROTOCOL_VERSION, 0x01, 0, 0, 0, 0];
        let result = decode(&buf);
        assert!(matches!(result, Err(ProtocolError::InvalidMagic)));
    }

    #[test]
    fn test_unsupported_version() {
        let buf = [0x53, 0x53, 99, 0x01, 0, 0, 0, 0];
        let result = decode(&buf);
        assert!(matches!(result, Err(ProtocolError::UnsupportedVersion(99))));
    }

    #[test]
    fn test_incomplete_message() {
        let buf = [0x53, 0x53]; // only 2 bytes
        let result = decode(&buf);
        assert!(matches!(result, Err(ProtocolError::IncompleteMessage { .. })));
    }

    #[test]
    fn test_roundtrip_control_messages() {
        for msg in [Message::Play, Message::Pause, Message::Stop, Message::Disconnect] {
            let encoded = encode(&msg).unwrap();
            let (decoded, consumed) = decode(&encoded).unwrap();
            assert_eq!(consumed, encoded.len());
            assert_eq!(
                std::mem::discriminant(&msg),
                std::mem::discriminant(&decoded)
            );
        }
    }

    fn roundtrip(msg: Message) -> Message {
        let encoded = encode(&msg).unwrap();
        let (decoded, consumed) = decode(&encoded).unwrap();
        assert_eq!(consumed, encoded.len());
        decoded
    }

    #[test]
    fn test_roundtrip_speaker_settings() {
        let settings = SpeakerSettings {
            volume: 0.8,
            muted: true,
            channel_mode: ChannelMode::Right,
            delay_ms: -12.5,
            phase_inverted: true,
            balance: -0.25,
        };
        match roundtrip(Message::SpeakerSettings(settings)) {
            Message::SpeakerSettings(s) => assert_eq!(s, settings),
            other => panic!("Expected SpeakerSettings, got {:?}", other.msg_type()),
        }
    }

    #[test]
    fn test_invalid_channel_mode_is_rejected() {
        let mut encoded = encode(&Message::SpeakerSettings(SpeakerSettings::default())).unwrap();
        encoded[HEADER_SIZE + 5] = 9; // channel mode byte
        assert!(matches!(decode(&encoded), Err(ProtocolError::InvalidPayload(_))));
    }

    #[test]
    fn test_roundtrip_test_tone_and_report() {
        let tone = TestTone { frequency_hz: 440.0, duration_ms: 1500 };
        match roundtrip(Message::TestTone(tone)) {
            Message::TestTone(t) => assert_eq!(t, tone),
            other => panic!("Expected TestTone, got {:?}", other.msg_type()),
        }

        let report = SpeakerReport {
            synced: true,
            clock_offset_ms: -3.25,
            rtt_ms: 2.5,
            drift_ms_per_s: 0.01,
            buffer_ms: 480.0,
            output_latency_ms: 12.0,
            packets_received: 123_456,
            packets_dropped: 7,
        };
        match roundtrip(Message::SpeakerReport(report)) {
            Message::SpeakerReport(r) => assert_eq!(r, report),
            other => panic!("Expected SpeakerReport, got {:?}", other.msg_type()),
        }
    }

    #[test]
    fn test_roundtrip_volume() {
        let msg = Message::Volume(VolumeMessage { volume: 0.75 });
        let encoded = encode(&msg).unwrap();
        let (decoded, _) = decode(&encoded).unwrap();

        match decoded {
            Message::Volume(vol) => {
                assert!((vol.volume - 0.75).abs() < f32::EPSILON);
            }
            _ => panic!("Expected Volume"),
        }
    }

    #[test]
    fn test_roundtrip_queue_and_upload_messages() {
        let queue = QueueSnapshot {
            items: vec![QueueItem {
                id: "q1".into(),
                title: "Track One".into(),
                file_name: "track.mp3".into(),
                duration_ms: 185_000,
                added_by: "Alex".into(),
                added_by_id: uuid::Uuid::new_v4(),
                source: "upload".into(),
            }],
            current_id: Some("q1".into()),
        };
        let (decoded, _) = decode(&encode(&Message::QueueState(queue.clone())).unwrap()).unwrap();
        match decoded {
            Message::QueueState(q) => assert_eq!(q, queue),
            _ => panic!("Expected QueueState"),
        }

        let cmd = QueueCommand::Jump { id: "q1".into() };
        let (decoded, _) = decode(&encode(&Message::QueueAction(cmd.clone())).unwrap()).unwrap();
        match decoded {
            Message::QueueAction(c) => assert_eq!(c, cmd),
            _ => panic!("Expected QueueAction"),
        }

        let add_music = QueueAddMusicMessage {
            title: "Cradles".into(),
            artist: Some("Sub Urban".into()),
            source: "spotify".into(),
            uri: "spotify:track:12345".into(),
            duration_ms: 209_000,
        };
        let (decoded, _) = decode(&encode(&Message::QueueAddMusic(add_music.clone())).unwrap()).unwrap();
        match decoded {
            Message::QueueAddMusic(m) => assert_eq!(m, add_music),
            _ => panic!("Expected QueueAddMusic"),
        }

        let np = NowPlayingInfo {
            title: "Iraada".into(),
            artist: Some("NIYAM".into()),
            source: "spotify".into(),
            playing: true,
            position_ms: 42_000,
            duration_ms: 258_000,
            artwork_url: Some("https://i.scdn.co/image/abc123".into()),
        };
        let (decoded, _) = decode(&encode(&Message::NowPlaying(np.clone())).unwrap()).unwrap();
        match decoded {
            Message::NowPlaying(got) => assert_eq!(got, np),
            _ => panic!("Expected NowPlaying"),
        }

        let rc = RemoteControlCommand::Seek { position_ms: 95_000 };
        let (decoded, _) = decode(&encode(&Message::RemoteControl(rc.clone())).unwrap()).unwrap();
        match decoded {
            Message::RemoteControl(got) => assert_eq!(got, rc),
            _ => panic!("Expected RemoteControl"),
        }

        let chunk = TrackUploadChunk {
            upload_id: "up-1".into(),
            data: vec![1, 2, 3, 4, 5],
        };
        let (decoded, _) = decode(&encode(&Message::TrackUploadChunk(chunk.clone())).unwrap()).unwrap();
        match decoded {
            Message::TrackUploadChunk(c) => assert_eq!(c, chunk),
            _ => panic!("Expected TrackUploadChunk"),
        }
    }
}
