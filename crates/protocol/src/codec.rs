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
            let name_bytes = hello.device_name.as_bytes();
            buf.write_u8(name_bytes.len() as u8)?;
            buf.write_all(name_bytes)?;
            buf.write_u8(hello.platform as u8)?;
        }
        Message::Welcome(welcome) => {
            buf.write_all(welcome.session_id.as_bytes())?;
            buf.write_u32::<LittleEndian>(welcome.sample_rate)?;
            buf.write_u16::<LittleEndian>(welcome.channels)?;
            buf.write_u8(welcome.codec as u8)?;
        }
        Message::SyncRequest(req) => {
            buf.write_u64::<LittleEndian>(req.t1)?;
            buf.write_u32::<LittleEndian>(req.sequence)?;
        }
        Message::SyncResponse(resp) => {
            buf.write_u64::<LittleEndian>(resp.t1)?;
            buf.write_u64::<LittleEndian>(resp.t2)?;
            buf.write_u64::<LittleEndian>(resp.t3)?;
            buf.write_u32::<LittleEndian>(resp.sequence)?;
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
        Message::Play | Message::Pause | Message::Stop | Message::Disconnect => {
            // No payload
        }
        Message::Seek(seek) => {
            buf.write_u64::<LittleEndian>(seek.position)?;
        }
        Message::Volume(vol) => {
            buf.write_f32::<LittleEndian>(vol.volume)?;
        }
        Message::Heartbeat(hb) => {
            buf.write_u64::<LittleEndian>(hb.timestamp)?;
        }
        Message::Error(err) => {
            buf.write_u8(err.code)?;
            let msg_bytes = err.message.as_bytes();
            buf.write_u16::<LittleEndian>(msg_bytes.len() as u16)?;
            buf.write_all(msg_bytes)?;
        }
    }

    Ok(buf)
}

fn decode_payload(msg_type: MessageType, payload: &[u8]) -> Result<Message, ProtocolError> {
    let mut cursor = Cursor::new(payload);

    match msg_type {
        MessageType::Hello => {
            let mut uuid_bytes = [0u8; 16];
            cursor.read_exact(&mut uuid_bytes)?;
            let device_id = uuid::Uuid::from_bytes(uuid_bytes);

            let name_len = cursor.read_u8()? as usize;
            let mut name_bytes = vec![0u8; name_len];
            cursor.read_exact(&mut name_bytes)?;
            let device_name = String::from_utf8(name_bytes)
                .map_err(|e| ProtocolError::InvalidPayload(e.to_string()))?;

            let platform = Platform::from_u8(cursor.read_u8()?)
                .ok_or_else(|| ProtocolError::InvalidPayload("invalid platform".into()))?;

            Ok(Message::Hello(HelloMessage {
                device_id,
                device_name,
                platform,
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
            let t1 = cursor.read_u64::<LittleEndian>()?;
            let sequence = cursor.read_u32::<LittleEndian>()?;
            Ok(Message::SyncRequest(SyncRequest { t1, sequence }))
        }
        MessageType::SyncResponse => {
            let t1 = cursor.read_u64::<LittleEndian>()?;
            let t2 = cursor.read_u64::<LittleEndian>()?;
            let t3 = cursor.read_u64::<LittleEndian>()?;
            let sequence = cursor.read_u32::<LittleEndian>()?;
            Ok(Message::SyncResponse(SyncResponse { t1, t2, t3, sequence }))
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
        MessageType::Play => Ok(Message::Play),
        MessageType::Pause => Ok(Message::Pause),
        MessageType::Stop => Ok(Message::Stop),
        MessageType::Disconnect => Ok(Message::Disconnect),
        MessageType::Seek => {
            let position = cursor.read_u64::<LittleEndian>()?;
            Ok(Message::Seek(SeekMessage { position }))
        }
        MessageType::Volume => {
            let volume = cursor.read_f32::<LittleEndian>()?;
            Ok(Message::Volume(VolumeMessage { volume }))
        }
        MessageType::Heartbeat => {
            let timestamp = cursor.read_u64::<LittleEndian>()?;
            Ok(Message::Heartbeat(HeartbeatMessage { timestamp }))
        }
        MessageType::Error => {
            let code = cursor.read_u8()?;
            let msg_len = cursor.read_u16::<LittleEndian>()? as usize;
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
        });

        let encoded = encode(&msg).unwrap();
        let (decoded, consumed) = decode(&encoded).unwrap();
        assert_eq!(consumed, encoded.len());

        match decoded {
            Message::Hello(hello) => {
                assert_eq!(hello.device_name, "TestMac");
                assert_eq!(hello.platform, Platform::MacOS);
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
            t1: 123456789,
            sequence: 7,
        });

        let encoded = encode(&msg).unwrap();
        let (decoded, _) = decode(&encoded).unwrap();

        match decoded {
            Message::SyncRequest(req) => {
                assert_eq!(req.t1, 123456789);
                assert_eq!(req.sequence, 7);
            }
            _ => panic!("Expected SyncRequest"),
        }
    }

    #[test]
    fn test_roundtrip_sync_response() {
        let msg = Message::SyncResponse(SyncResponse {
            t1: 100,
            t2: 200,
            t3: 300,
            sequence: 1,
        });

        let encoded = encode(&msg).unwrap();
        let (decoded, _) = decode(&encoded).unwrap();

        match decoded {
            Message::SyncResponse(resp) => {
                assert_eq!(resp.t1, 100);
                assert_eq!(resp.t2, 200);
                assert_eq!(resp.t3, 300);
                assert_eq!(resp.sequence, 1);
            }
            _ => panic!("Expected SyncResponse"),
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
}
