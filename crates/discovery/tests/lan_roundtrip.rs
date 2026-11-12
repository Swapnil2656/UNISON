//! Advertise a session and find it again by code, through the real mDNS stack
//! of this machine. Ignored by default because it needs a network interface
//! that allows multicast: run with `cargo test -p syncspeaker-discovery -- --ignored`.

use std::time::Duration;
use syncspeaker_discovery::{find_host, generate_code, ServiceAdvertiser};

#[test]
#[ignore = "needs a multicast-capable network interface"]
fn host_is_found_by_its_code_and_not_by_another() {
    let code = generate_code();
    let advertiser = ServiceAdvertiser::start(&code, "Test Host", 4953, 2).unwrap();

    let found = find_host(&code, Duration::from_secs(5))
        .unwrap()
        .expect("host should be discoverable by its code");
    assert_eq!(found.code, code);
    assert_eq!(found.port, 4953);
    assert_eq!(found.name, "Test Host");
    assert_eq!(found.protocol_version, Some(2));
    assert!(!found.addresses.is_empty());

    let other = if code == "11111" { "22222" } else { "11111" };
    assert!(find_host(other, Duration::from_secs(2)).unwrap().is_none());

    drop(advertiser);
    // The "goodbye" announcement is still crossing the network for a
    // moment; a search started in that instant can overhear it.
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        find_host(&code, Duration::from_secs(2)).unwrap().is_none(),
        "session should disappear once the host stops"
    );
}
