import socket

def test_tunnel(port):
    print(f"Connecting to bore.pub:{port}...")
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.settimeout(5)
    try:
        s.connect(("bore.pub", port))
        print("Connected! Waiting for data...")
        data = s.recv(1024)
        print(f"Received {len(data)} bytes")
    except Exception as e:
        print(f"Error: {e}")
    finally:
        s.close()

import sys
if len(sys.argv) > 1:
    test_tunnel(int(sys.argv[1]))
