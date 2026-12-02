"""Spike: the CLI side. Stands in for `mod texture open|export`.

    python3 krita_cli.py new <file.kra>        launches Krita if needed
    python3 krita_cli.py layer <png> | reference <png> | save | state
    python3 krita_cli.py export <out.png>

FIXME: fake. No timeout tuning, no editor preference.
"""

import json
import os
import socket
import subprocess
import sys
import time

SOCKET = os.path.join(os.environ.get("XDG_RUNTIME_DIR", "/tmp"), "mc-textures-krita.sock")
ARG_RAW = {"explore": "filter"}
ARG = {"screenshot": "png", "new": "path", "open": "path", "layer": "png", "reference": "png", "export": "png"}


def connect():
    s = socket.socket(socket.AF_UNIX)
    s.connect(SOCKET)
    return s


def ensure_krita():
    if os.environ.get("NO_LAUNCH"):
        return connect()
    try:
        return connect()
    except OSError:
        subprocess.Popen(["krita", "--nosplash"], stdout=subprocess.DEVNULL,
                         stderr=subprocess.DEVNULL, start_new_session=True)
        for _ in range(120):
            time.sleep(0.5)
            try:
                return connect()
            except OSError:
                pass
        sys.exit("Krita did not open its socket within 60 s")


def main():
    cmd = sys.argv[1]
    req = {"cmd": cmd}
    if cmd in ARG_RAW:
        req[ARG_RAW[cmd]] = sys.argv[2]
    elif cmd in ARG:
        req[ARG[cmd]] = os.path.abspath(sys.argv[2])
    s = ensure_krita()
    s.sendall((json.dumps(req) + "\n").encode())
    print(s.makefile().readline().strip())


if __name__ == "__main__":
    main()
