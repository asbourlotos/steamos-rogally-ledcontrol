"""Real-binary regression tests for abandoned sockets, repeated refreshes, and server exit.
Uses demo mode; never writes to hardware or touches the lighting service.
"""
import concurrent.futures
import json
import os
import re
from pathlib import Path
import signal
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request
from urllib.parse import urlparse

binary = sys.argv[1] if len(sys.argv) > 1 else "target/x86_64-unknown-linux-musl/release/allyrgb"
with tempfile.TemporaryDirectory() as state:
    env = dict(os.environ, XDG_STATE_HOME=state)
    def start():
        p = subprocess.Popen([binary, "ui", "--demo", "--no-open"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env)
        url = p.stdout.readline().strip().split(" ")[1]
        log = Path(p.stdout.readline().strip().removeprefix("Diagnostic log: "))
        assert log.exists() and log.stat().st_mode & 0o777 == 0o600
        return p, url, log

    def get(url, path="health"):
        with urllib.request.urlopen(url + path, timeout=3) as r:
            return json.load(r)

    p, url, log = start()
    sockets = []
    try:
        endpoint = urlparse(url)
        # Browser speculative connection or partial request must not monopolize the listener.
        for _ in range(4):
            s = socket.create_connection((endpoint.hostname, endpoint.port), timeout=2)
            s.sendall(b"GET / HTTP/1.1\r\n")
            sockets.append(s)
        begin = time.monotonic()
        assert get(url, "status")["demo"]
        assert time.monotonic() - begin < 2
        # A drip-fed header must still hit the absolute deadline.
        for _ in range(5):
            try: sockets[0].sendall(b"x")
            except OSError: pass
            time.sleep(0.9)
        for s in sockets:
            s.settimeout(2)
            assert s.recv(1) == b"", "abandoned socket not released"
        with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
            for value in pool.map(lambda _: get(url,"status"), range(100)):
                assert value["demo"]
        # Optional real idle soak; heartbeat should remain present while no browser is active.
        if "--soak" in sys.argv[2:]:
            time.sleep(65)
            assert "heartbeat" in log.read_text()
        assert get(url)["ok"]
        p.send_signal(signal.SIGINT)
        assert p.wait(timeout=5) == 0
        contents = log.read_text()
        assert "requested_shutdown=true" in contents and "I/O:" in contents
        assert endpoint.path.strip("/") not in contents
    finally:
        for s in sockets: s.close()
        if p.poll() is None:
            p.terminate()
            p.wait(timeout=5)

    p, url, log = start()
    try:
        # Simulate an externally killed *only this test's child*, not a crash in lighting hardware.
        match = re.search(r"pid=(\d+) INFO UI server started", log.read_text())
        assert match, "server startup PID missing"
        pid = int(match.group(1))
        assert pid != p.pid
        os.kill(pid, signal.SIGKILL)
        assert p.wait(timeout=5) != 0
        contents = log.read_text()
        assert "signal=Some(9)" in contents and "requested_shutdown=false" in contents
        assert "Diagnostic log:" in p.stderr.read()
    finally:
        if p.poll() is None:
            p.terminate()
            p.wait(timeout=5)
print("Resilience passed: simultaneous stalled connections, absolute deadline, 100 refreshes, clean Ctrl+C, unexpected server exit and private logs.")
