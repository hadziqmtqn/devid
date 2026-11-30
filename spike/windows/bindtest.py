"""W1 question 5: which of Devid's ports can this process listen on?

    python bindtest.py <out.json> [port ...]      (default ports: tcp 80, 443, 53 and udp 53)

Run under a restricted token (winjob.spawn_restricted) it shows what a process without admin
rights can do. Each entry is "ok" or the Windows socket error; `admin` says whether this process's
token has the Administrators group enabled.
"""

import ctypes
import json
import socket
import sys

out = sys.argv[1]
ports = [int(p) for p in sys.argv[2:]] or None
checks = [("tcp", p) for p in (ports or [80, 443, 53])] + ([] if ports else [("udp", 53)])
result = {"admin": bool(ctypes.windll.shell32.IsUserAnAdmin())}
for proto, port in checks:
    kind = socket.SOCK_STREAM if proto == "tcp" else socket.SOCK_DGRAM
    s = socket.socket(socket.AF_INET, kind)
    try:
        s.bind(("127.0.0.1", port))
        if proto == "tcp":
            s.listen(1)
        result[f"{proto}/{port}"] = "ok"
    except OSError as e:
        result[f"{proto}/{port}"] = f"{getattr(e, 'winerror', None)} {e.strerror}"
    finally:
        s.close()
with open(out, "w", encoding="utf-8") as f:
    json.dump(result, f)
