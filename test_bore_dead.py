import socket
import threading
import subprocess
import time

# Start bore to a DEAD local port (9999)
proc = subprocess.Popen(["/Users/swapnilsen/.cargo/bin/bore", "local", "9999", "--to", "bore.pub"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

port = None
# read stdout because tracing prints to stdout sometimes
for line in proc.stdout:
    print(f"bore: {line.strip()}")
    if "listening at bore.pub:" in line:
        port = int(line.split(":")[-1].strip())
        break

if port:
    print(f"Connecting client to bore.pub:{port}")
    client = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    try:
        client.settimeout(5)
        client.connect(("bore.pub", port))
        print("Connected! Now receiving...")
        client.recv(1024)
        print("Received data?!")
    except Exception as e:
        print(f"Client error: {e}")
    client.close()

proc.terminate()
