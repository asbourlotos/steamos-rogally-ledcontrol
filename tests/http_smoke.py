"""End-to-end binary/localhost bridge test; no browser or hardware required."""
import json
import os
import tempfile
import subprocess
import sys
import urllib.request
import urllib.error

binary=sys.argv[1] if len(sys.argv)>1 else "target/x86_64-unknown-linux-musl/release/allyrgb"
status=json.loads(subprocess.check_output([binary,"status","--json"]))
assert "last_mcu_brightness" in status
assert "service_state" in status
# Direct unprivileged invocation of the admin-only entry point must fail.
assert subprocess.run([binary,"admin-root","stop"],capture_output=True).returncode != 0
if not status["supported"]:
    assert subprocess.run([binary,"off"],capture_output=True).returncode != 0

def test(demo):
    args=[binary,"ui","--no-open"]+(["--demo"] if demo else [])
    temp=tempfile.TemporaryDirectory()
    p=subprocess.Popen(args,stdout=subprocess.PIPE,text=True,env=dict(os.environ,XDG_STATE_HOME=temp.name))
    try:
        url=p.stdout.readline().strip().split(" ")[1]
        origin=url.split("/",3)[:3]
        origin="/".join(origin)
        assert origin.startswith("http://127.0.0.1:")
        def request(path,data=None,origin=origin,expect=200):
            headers={"Origin":origin,"Content-Type":"text/plain"} if data else {}
            req=urllib.request.Request(url+path,data=data,headers=headers)
            try:
                with urllib.request.urlopen(req,timeout=4) as r:
                    assert r.status==expect
                    return r.read().decode()
            except urllib.error.HTTPError as e:
                assert e.code==expect,(e.code,expect)
                return e.read().decode()
        assert "Ally RGB Control" in request("")
        actual=json.loads(request("status"))
        assert actual["demo"]==demo
        if demo:
            for cmd in ["off","brightness 50","sleep off","color #123456","effect rainbow #123456 slow right --experimental","power off off off off --experimental","brightness 66 --experimental"]:
                assert "Demo mode" in json.loads(request("command",cmd.encode()))["message"]
        elif not status["supported"]:
            assert actual==status
            assert "Hardware controls unavailable" in json.loads(request("command",b"off",expect=422))["error"]
        request("command",b"off",origin="https://evil.example",expect=403)
        request("command",b"ui",expect=403)
        request("command",b"admin-root sync static #ffffff medium right 33",expect=403)
        request("command",b"permission-grant /dev/hidraw1",expect=403)
        request("command",b"profile-stop extra",expect=403)
        request("command",b"profile-activate shell #ffffff medium right 33",expect=403)
        if demo:
            for cmd in ["profile-activate wave random slow right 33","profile-stop","permission-grant","permission-revoke","permission-sleep-grant --terminal","permission-sleep-revoke","profile-activate strobe #123456 fast right 33","profile-activate scanner random fast left 33"]:
                assert "Demo mode" in json.loads(request("command",cmd.encode()))["message"]
        elif not status["supported"]:
            for cmd in ["profile-activate wave random slow right 33","profile-stop","permission-grant"]:
                assert "Unsupported hardware" in json.loads(request("command",cmd.encode(),expect=422))["error"]
        request("command",b"off",origin="null",expect=403)
        request("command",b"x"*513,expect=400)
    finally:
        p.terminate()
        p.wait(timeout=5)
        temp.cleanup()

test(True)
test(False)
print("HTTP bridge integration passed: demo/real CLI status, write gate, unsupported hardware, request restrictions.")
