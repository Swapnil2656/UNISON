//! End-to-end tests of the host/client connection over real local sockets.

use std::time::Duration;

use syncspeaker_network::{ConnectError, StreamClient, StreamServer};
use syncspeaker_protocol::{self as proto, AudioPacket, Message};
use tokio::io::AsyncWriteExt;
use tokio::time::timeout;

const CODE: &str = "48213";

async fn start_server() -> (StreamServer, u16) {
    let server = StreamServer::new(Some(0), CODE); // port 0 = any free port
    let addr = server.start().await.expect("server starts");
    (server, addr.port())
}

async fn wait_for_clients(server: &StreamServer, count: usize) {
    for _ in 0..200 {
        if server.clients().len() == count {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("expected {count} clients, have {}", server.clients().len());
}

fn packet(sequence: u32) -> AudioPacket {
    AudioPacket {
        stream_id: 1,
        sequence,
        timestamp: 1_000_000_000 + sequence as u64 * proto::CHUNK_DURATION_NS,
        samples: (0..proto::SAMPLES_PER_CHUNK).map(|i| i as f32 / 4096.0).collect(),
    }
}

#[tokio::test]
async fn right_code_joins_and_receives_audio_in_order() {
    let (server, port) = start_server().await;
    let client = StreamClient::new("Test Speaker".into());
    let mut conn = client.connect("127.0.0.1", port, CODE).await.expect("joins");

    assert_eq!(conn.stream.sample_rate, proto::DEFAULT_SAMPLE_RATE);
    assert_eq!(conn.stream.channels, proto::DEFAULT_CHANNELS);

    wait_for_clients(&server, 1).await;
    assert_eq!(server.clients()[0].device_name, "Test Speaker");

    for seq in 0..50 {
        server.broadcast_audio(&packet(seq)).unwrap();
    }
    for seq in 0..50 {
        let received = timeout(Duration::from_secs(2), conn.incoming.recv())
            .await
            .expect("audio arrives")
            .expect("connection stays open");
        match received.message {
            Message::AudioData(p) => {
                assert_eq!(p.sequence, seq);
                assert_eq!(p.timestamp, packet(seq).timestamp);
                assert_eq!(p.samples, packet(seq).samples);
            }
            other => panic!("expected audio, got {:?}", other.msg_type()),
        }
    }
}

#[tokio::test]
async fn sync_request_is_answered_with_host_times() {
    let (_server, port) = start_server().await;
    let client = StreamClient::new("Test Speaker".into());
    let mut conn = client.connect("127.0.0.1", port, CODE).await.expect("joins");

    let sent_at = proto::now_ns();
    conn.outgoing
        .send(Message::SyncRequest(proto::SyncRequest { client_send_time: sent_at }))
        .await
        .unwrap();

    let received = timeout(Duration::from_secs(2), conn.incoming.recv())
        .await
        .expect("response arrives")
        .expect("connection stays open");
    match received.message {
        Message::SyncResponse(resp) => {
            // Same machine, same clock: the four timestamps must be in order.
            assert_eq!(resp.client_send_time, sent_at);
            assert!(resp.host_recv_time >= sent_at);
            assert!(resp.host_send_time >= resp.host_recv_time);
            assert!(received.received_at_ns >= resp.host_send_time);
            assert!(received.received_at_ns - sent_at < 1_000_000_000);
        }
        other => panic!("expected sync response, got {:?}", other.msg_type()),
    }
}

#[tokio::test]
async fn wrong_code_is_rejected_and_not_listed() {
    let (server, port) = start_server().await;
    let client = StreamClient::new("Stranger".into());

    let err = client
        .connect("127.0.0.1", port, "11111")
        .await
        .err()
        .expect("must be rejected");
    assert!(matches!(err, ConnectError::Rejected(_)), "{err:?}");
    assert!(!err.should_try_next_address());

    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(server.clients().is_empty());
}

#[tokio::test]
async fn client_leaving_is_noticed_by_the_host() {
    let (server, port) = start_server().await;
    let client = StreamClient::new("Test Speaker".into());
    let conn = client.connect("127.0.0.1", port, CODE).await.expect("joins");
    wait_for_clients(&server, 1).await;

    drop(conn);
    wait_for_clients(&server, 0).await;
}

#[tokio::test]
async fn host_stopping_is_noticed_by_the_client() {
    let (server, port) = start_server().await;
    let client = StreamClient::new("Test Speaker".into());
    let mut conn = client.connect("127.0.0.1", port, CODE).await.expect("joins");
    wait_for_clients(&server, 1).await;

    drop(server);
    let end = timeout(Duration::from_secs(2), conn.incoming.recv())
        .await
        .expect("client notices the host is gone");
    assert!(end.is_none());

    // And the port is free again for the next session.
    let again = StreamServer::new(Some(port), CODE);
    again.start().await.expect("port is released");
}

#[tokio::test]
async fn something_that_is_not_syncspeaker_is_recognised() {
    // A listener that answers like a web server.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
        }
    });

    let client = StreamClient::new("Test Speaker".into());
    let err = client.connect("127.0.0.1", port, CODE).await.err().unwrap();
    assert!(matches!(err, ConnectError::NotSyncSpeaker(_)), "{err:?}");
    assert!(err.should_try_next_address());
}

#[tokio::test]
async fn nothing_listening_is_unreachable() {
    // Bind then drop to get a port that is very likely closed.
    let port = {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        l.local_addr().unwrap().port()
    };
    let client = StreamClient::new("Test Speaker".into());
    let err = client.connect("127.0.0.1", port, CODE).await.err().unwrap();
    assert!(matches!(err, ConnectError::Unreachable(_)), "{err:?}");
}

/// A port on this machine with nothing listening on it.
async fn closed_port() -> u16 {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    l.local_addr().unwrap().port()
}

fn local(port: u16) -> std::net::SocketAddr {
    std::net::SocketAddr::from(([127, 0, 0, 1], port))
}

#[tokio::test]
async fn scanning_finds_the_host_with_the_right_code_among_many_addresses() {
    // A network with: nothing at most addresses, something that is not
    // SyncSpeaker, two sessions with other codes, and the one we want.
    let web_server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let web_port = web_server.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = web_server.accept().await {
            let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
        }
    });
    let other_a = StreamServer::new(Some(0), "11111");
    let other_a_port = other_a.start().await.unwrap().port();
    let other_b = StreamServer::new(Some(0), "22222");
    let other_b_port = other_b.start().await.unwrap().port();
    let (wanted, wanted_port) = start_server().await;

    let mut addresses = Vec::new();
    for _ in 0..40 {
        addresses.push(local(closed_port().await));
    }
    addresses.extend([local(web_port), local(other_a_port), local(other_b_port)]);
    addresses.insert(17, local(wanted_port));

    let client = std::sync::Arc::new(StreamClient::new("Test Speaker".into()));
    let started = std::time::Instant::now();
    let (address, mut conn) = client
        .connect_first(addresses, CODE)
        .await
        .expect("finds the session");
    assert_eq!(address, local(wanted_port));
    assert!(started.elapsed() < Duration::from_secs(3), "took {:?}", started.elapsed());

    // It is a working connection to the right host, and only to that one.
    wait_for_clients(&wanted, 1).await;
    wanted.broadcast_audio(&packet(7)).unwrap();
    let received = timeout(Duration::from_secs(2), conn.incoming.recv()).await.unwrap().unwrap();
    assert!(matches!(received.message, Message::AudioData(p) if p.sequence == 7));
    assert!(other_a.clients().is_empty());
    assert!(other_b.clients().is_empty());
}

#[tokio::test]
async fn scanning_tries_addresses_beyond_the_first_wave() {
    // More addresses than are tried at once, with the host at the very end:
    // it is only found if each finished attempt makes room for the next.
    let count = syncspeaker_network::MAX_ATTEMPTS_IN_FLIGHT * 2 + 10;
    let mut addresses = Vec::with_capacity(count + 1);
    for _ in 0..count {
        addresses.push(local(closed_port().await));
    }
    let (_server, port) = start_server().await;
    addresses.push(local(port));

    let client = std::sync::Arc::new(StreamClient::new("Test Speaker".into()));
    let (address, _conn) = timeout(Duration::from_secs(10), client.connect_first(addresses, CODE))
        .await
        .expect("finishes")
        .expect("finds the host at the end of the list");
    assert_eq!(address, local(port));
}

#[tokio::test]
async fn scanning_reports_nothing_when_no_host_has_the_code() {
    let other = StreamServer::new(Some(0), "11111");
    let other_port = other.start().await.unwrap().port();
    let mut addresses = vec![local(other_port)];
    for _ in 0..20 {
        addresses.push(local(closed_port().await));
    }

    let client = std::sync::Arc::new(StreamClient::new("Test Speaker".into()));
    assert!(client.connect_first(addresses, CODE).await.is_none());
    assert!(client.connect_first(Vec::new(), CODE).await.is_none());
}

#[tokio::test]
async fn second_host_on_the_same_port_gets_a_clear_error() {
    let (_server, port) = start_server().await;
    let second = StreamServer::new(Some(port), CODE);
    let err = second.start().await.err().expect("port is taken");
    assert!(format!("{err:#}").contains("already in use"), "{err:#}");
}

#[tokio::test]
async fn encrypted_session_streams_audio_and_sync_end_to_end() {
    let server = StreamServer::new(Some(0), CODE).with_encryption(true);
    let port = server.start().await.unwrap().port();
    assert!(server.is_encrypted());

    let client = StreamClient::new("Encrypted Speaker".into());
    let mut conn = client.connect("127.0.0.1", port, CODE).await.unwrap();
    assert!(conn.encrypted);
    assert!(conn.stream.encrypted);

    let packet = AudioPacket {
        stream_id: 7,
        sequence: 42,
        timestamp: 999_000,
        samples: vec![0.25, -0.25, 0.5, -0.5],
    };
    server.broadcast_audio(&packet).unwrap();

    let received = tokio::time::timeout(std::time::Duration::from_secs(2), conn.incoming.recv())
        .await
        .expect("timed out waiting for encrypted audio")
        .expect("connection closed");
    match received.message {
        Message::AudioData(p) => {
            assert_eq!(p.stream_id, 7);
            assert_eq!(p.sequence, 42);
            assert_eq!(p.timestamp, 999_000);
            assert_eq!(p.samples, packet.samples);
        }
        other => panic!("Expected AudioData, got {:?}", other.msg_type()),
    }

    conn.outgoing
        .send(Message::SyncRequest(proto::SyncRequest { client_send_time: 123 }))
        .await
        .unwrap();
    let sync = tokio::time::timeout(std::time::Duration::from_secs(2), conn.incoming.recv())
        .await
        .expect("timed out waiting for encrypted sync response")
        .expect("connection closed");
    match sync.message {
        Message::SyncResponse(r) => assert_eq!(r.client_send_time, 123),
        other => panic!("Expected SyncResponse, got {:?}", other.msg_type()),
    }
}
