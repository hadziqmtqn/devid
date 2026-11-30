"""W1 question 4: a stand-in for Devid's DNS (crates/daemon/src/dns.rs) on Windows.

    python dns_server.py <address> <port> <log file>

Answers like dns.rs: an A query for any name under `.test` gets 127.0.0.1 with TTL 60, any other
type under `.test` gets an empty NOERROR answer, and a name outside `.test` is REFUSED. It serves
UDP and TCP, since the Windows DNS client retries over TCP after a truncated reply, and logs each
query as `<transport> <name> <type>`.
"""

import socket
import socketserver
import struct
import sys
import threading

ADDRESS, PORT, LOG = sys.argv[1], int(sys.argv[2]), sys.argv[3]
TLD = "test"
lock = threading.Lock()


def log(line):
    with lock, open(LOG, "a", encoding="utf-8") as f:
        f.write(line + "\n")


def question(query):
    """The lowercased name, QTYPE and the offset just past QCLASS, or None."""
    labels, i = [], 12
    while i < len(query):
        n = query[i]
        if n == 0:
            i += 1
            break
        if n & 0xC0 or i + 1 + n > len(query):
            return None
        labels.append(query[i + 1 : i + 1 + n].decode("ascii", "replace").lower())
        i += 1 + n
    if i + 4 > len(query):
        return None
    qtype, qclass = struct.unpack("!HH", query[i : i + 4])
    return ".".join(labels), qtype, qclass, i + 4


def answer(query, transport):
    if len(query) < 12:
        return None
    q = question(query)
    ident, flags = struct.unpack("!HH", query[:4])
    rd = flags & 0x0100
    if q is None:
        return struct.pack("!HHHHHH", ident, 0x8000 | rd | 1, 0, 0, 0, 0)
    name, qtype, qclass, end = q
    log(f"{transport} {name} {qtype}")
    body = query[12:end]
    if not (name == TLD or name.endswith("." + TLD)):
        return struct.pack("!HHHHHH", ident, 0x8400 | rd | 5, 1, 0, 0, 0) + body
    if qtype == 1 and qclass == 1:
        rr = struct.pack("!HHHIH", 0xC00C, 1, 1, 60, 4) + socket.inet_aton("127.0.0.1")
        return struct.pack("!HHHHHH", ident, 0x8400 | rd, 1, 1, 0, 0) + body + rr
    return struct.pack("!HHHHHH", ident, 0x8400 | rd, 1, 0, 0, 0) + body


class UDP(socketserver.BaseRequestHandler):
    def handle(self):
        data, sock = self.request
        reply = answer(data, "udp")
        if reply:
            sock.sendto(reply, self.client_address)


class TCP(socketserver.StreamRequestHandler):
    def handle(self):
        while True:
            head = self.rfile.read(2)
            if len(head) < 2:
                return
            data = self.rfile.read(struct.unpack("!H", head)[0])
            reply = answer(data, "tcp")
            if not reply:
                return
            self.wfile.write(struct.pack("!H", len(reply)) + reply)


family = socket.AF_INET6 if ":" in ADDRESS else socket.AF_INET


class UDPServer(socketserver.ThreadingUDPServer):
    address_family = family


class TCPServer(socketserver.ThreadingTCPServer):
    address_family = family
    daemon_threads = True


udp = UDPServer((ADDRESS, PORT), UDP)
tcp = TCPServer((ADDRESS, PORT), TCP)
threading.Thread(target=udp.serve_forever, daemon=True).start()
log(f"listening {ADDRESS} {PORT}")
tcp.serve_forever()
