import socket

try:
    s = socket.socket()
    s.settimeout(5)
    s.connect(("bore.pub", 40204))
    print("Connected?!")
except Exception as e:
    print(f"Failed: {e}")
