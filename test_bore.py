import socket
import threading
import subprocess
import time

def echo_server():
    server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    server.bind(("0.0.0.0", 5555))
    server.listen(1)
    print("Server listening on 5555")
    
    conn, addr = server.accept()
    print(f"Accepted connection from {addr}")
    
    data = conn.recv(1024)
    print(f"Server received: {data}")
    conn.sendall(data)
    conn.close()
    server.close()

threading.Thread(target=echo_server, daemon=True).start()
time.sleep(1)

# Start bore
proc = subprocess.Popen(["/Users/swapnilsen/.cargo/bin/bore", "local", "5555", "--to", "bore.pub"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

port = None
# read stderr because tracing prints to stderr
for line in proc.stdout:
    print(f"bore: {line.strip()}")
    if "listening at bore.pub:" in line:
        port = int(line.split(":")[-1].strip())
        break

if port:
    print(f"Connecting client to bore.pub:{port}")
    client = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    client.connect(("bore.pub", port))
    client.sendall(b"Hello Bore!")
    resp = client.recv(1024)
    print(f"Client received: {resp}")
    client.close()

proc.terminate()
