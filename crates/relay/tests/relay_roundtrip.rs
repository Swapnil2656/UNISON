//! End-to-end test: encrypted SyncSpeaker host <-> WS relay <-> encrypted client.

use std::time::Duration;

use syncspeaker_network::{StreamClient, StreamServer};
use syncspeaker_protocol::{self as proto, AudioPacket, Message};
use syncspeaker_relay::{normalize_relay_url, open_client_bridge, run_host_bridge, RelayServer};
use tokio::sync::oneshot;

#[tokio::test]
async fn encrypted_audio_and_sync_travel_through_ws_relay() {
    let relay = RelayServer::start("127.0.0.1:0").await.unwrap();
    let relay_url = relay.ws_url();

    let server = StreamServer::new(Some(0), "48213").with_encryption(true);
    let local_port = server.start().await.unwrap().port();

    let (ready_tx, ready_rx) = oneshot::channel();
    let host_relay_url = relay_url.clone();
    let host_task = tokio::spawn(async move {
        let _ = run_host_bridge(&host_relay_url, "48213", local_port, move || {
            let _ = ready_tx.send(());
        })
        .await;
    });
    tokio::time::timeout(Duration::from_secs(3), ready_rx)
        .await
        .expect("host bridge connected")
        .unwrap();

    let bridge = open_client_bridge(&relay_url, "48213").await.unwrap();
    let client = StreamClient::new("Dorm Speaker".into());
    let mut conn = client
        .connect("127.0.0.1", bridge.local_port, "48213")
        .await
        .unwrap();
    assert!(conn.encrypted);

    let packet = AudioPacket {
        stream_id: 1,
        sequence: 99,
        timestamp: 42_000_000,
        samples: vec![0.1, -0.1, 0.25, -0.25],
    };
    server.broadcast_audio(&packet).unwrap();

    let msg = tokio::time::timeout(Duration::from_secs(3), conn.incoming.recv())
        .await
        .expect("timed out waiting for relayed audio")
        .expect("relayed connection closed");
    match msg.message {
        Message::AudioData(p) => {
            assert_eq!(p.sequence, 99);
            assert_eq!(p.samples, packet.samples);
        }
        other => panic!("Expected AudioData, got {:?}", other.msg_type()),
    }

    conn.outgoing
        .send(Message::SyncRequest(proto::SyncRequest { client_send_time: 777 }))
        .await
        .unwrap();
    let sync = tokio::time::timeout(Duration::from_secs(3), conn.incoming.recv())
        .await
        .expect("timed out waiting for relayed sync response")
        .expect("relayed connection closed");
    match sync.message {
        Message::SyncResponse(r) => assert_eq!(r.client_send_time, 777),
        other => panic!("Expected SyncResponse, got {:?}", other.msg_type()),
    }

    host_task.abort();
}

#[test]
fn relay_url_normalization_handles_common_inputs() {
    assert_eq!(
        normalize_relay_url("https://relay.example.com/").unwrap(),
        "wss://relay.example.com"
    );
    assert_eq!(
        normalize_relay_url("relay.example.com").unwrap(),
        "wss://relay.example.com"
    );
    assert_eq!(
        normalize_relay_url("http://127.0.0.1:8080/").unwrap(),
        "ws://127.0.0.1:8080"
    );
    assert!(normalize_relay_url("   ").is_err());
}

#[tokio::test]
async fn plain_http_health_check_returns_200_ok() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let relay = RelayServer::start("127.0.0.1:0").await.unwrap();
    for path in ["/", "/health", "/healthz"] {
        let mut stream = tokio::net::TcpStream::connect(relay.local_addr()).await.unwrap();
        let req = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut resp = String::new();
        stream.read_to_string(&mut resp).await.unwrap();
        assert!(resp.starts_with("HTTP/1.1 200 OK\r\n"), "path {path}: {resp:?}");
        assert!(resp.ends_with("\r\n\r\nok"), "path {path}: {resp:?}");
    }

    // HEAD / should return 200 OK with empty body.
    let mut stream = tokio::net::TcpStream::connect(relay.local_addr()).await.unwrap();
    stream
        .write_all(b"HEAD / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut resp = String::new();
    stream.read_to_string(&mut resp).await.unwrap();
    assert!(resp.starts_with("HTTP/1.1 200 OK\r\n"), "HEAD /: {resp:?}");
    assert!(resp.ends_with("\r\n\r\n"), "HEAD /: {resp:?}");
}
