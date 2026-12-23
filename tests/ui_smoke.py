"""Optional development test: requires Python Playwright and Chromium.
No hardware writes; demo and unsupported-machine safety only.
"""
import json, os, subprocess, sys, urllib.request, urllib.error
from playwright.sync_api import sync_playwright, expect
import re
import tempfile
binary=sys.argv[1] if len(sys.argv)>1 else "target/x86_64-unknown-linux-musl/release/allyrgb"
s=json.loads(subprocess.check_output([binary,"status","--json"]))
assert "model" in s and "supported" in s and "last_mcu_brightness" in s
if not s["supported"]:
    assert subprocess.run([binary,"off"],capture_output=True).returncode != 0

temp=tempfile.TemporaryDirectory()
p=subprocess.Popen([binary,"ui","--demo","--no-open"],stdout=subprocess.PIPE,text=True,env=dict(os.environ,XDG_STATE_HOME=temp.name))
try:
    url=p.stdout.readline().strip().split(" ")[1]
    assert url.startswith("http://127.0.0.1:")
    # Reject unauthenticated or cross-origin writes.
    req=urllib.request.Request(url+"command",data=b"off",headers={"Origin":"https://evil.example","Content-Type":"text/plain"})
    try:
        urllib.request.urlopen(req)
        raise AssertionError("cross-origin command accepted")
    except urllib.error.HTTPError as e:
        assert e.code==403
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=os.environ.get("CHROMIUM_PATH"),headless=True,args=["--no-sandbox"])
        page=browser.new_page(viewport={"width":930,"height":780})
        errors=[]
        page.on("pageerror",lambda e:errors.append(str(e)))
        page.goto(url)
        expect(page.locator('#badge')).to_contain_text('DEMO')
        page.locator("#liveDetails summary").click()
        assert page.locator("#level").inner_text()=="60%"
        page.locator("#off").click()
        expect(page.locator('#level')).to_have_text('0%')
        page.locator("#sleepOn").click()
        expect(page.locator('#sleepstate')).to_have_text('On')
        page.locator("#color").fill("#00ff80")
        page.locator("#setColor").click()
        expect(page.locator('#colorstate')).to_have_text('0 255 128')
        assert page.locator("#applyEffect").is_disabled()
        page.locator("#experimental").check()
        page.locator("#color").fill("#ff0066")
        page.locator("#setColor").click()
        expect(page.locator('#lastEffect')).to_have_text('static #ff0066 medium right')
        page.locator("#mode").select_option("rainbow")
        page.locator("#applyEffect").click()
        expect(page.locator('#lastEffect')).to_have_text(re.compile('^rainbow'))
        page.locator("#mcuBrightness").select_option("66")
        page.locator("#applyMcuBrightness").click()
        expect(page.locator('#lastMcu')).to_have_text(re.compile('^66%'))
        page.locator("#applyPower").click()
        assert "Choose all four" in page.locator("#message").inner_text()
        for n in ["boot","awake","sleep","shutdown"]:
            page.locator("#power-"+n).select_option("off")
        page.locator("#applyPower").click()
        expect(page.locator('#lastPower')).to_have_text('off off off off')
        page.locator("#profileMode").select_option("starlight")
        page.locator("#profileRandom").select_option("random")
        page.locator("#profileSpeed").select_option("fast")
        page.locator("#previewProfile").click()
        expect(page.locator('#message')).to_contain_text('Demo mode')
        page.locator("#saveProfile").click()
        expect(page.locator("#savedProfile")).to_have_text("Starlight · Random color · Fast · Low")
        # New consumer flow: authentication-free demo, save & activate, stop, permission changes.
        page.locator("#saveActivate").click()
        expect(page.locator("#serviceState")).to_have_text("Animation running")
        expect(page.locator("#systemProfile")).to_have_text("Starlight · Random color · Fast · Low")
        assert page.locator("#previewProfile").is_disabled()
        page.locator("#stopProfile").click()
        expect(page.locator("#serviceState")).to_have_text("Restoration stopped")
        page.locator("#revokeAura").click()
        expect(page.locator("#permission")).to_have_text("Access needed")
        assert page.locator("#previewProfile").is_disabled()
        page.locator("#grantAura").click()
        expect(page.locator("#permission")).to_have_text("Access available")
        page.locator("#revokeSleep").click()
        expect(page.locator("#sleepOn")).to_be_disabled()
        page.locator("#grantSleep").click()
        expect(page.locator("#sleepOn")).to_be_enabled()
        page.locator("#profileMode").select_option("strobe")
        expect(page.locator("#strobeWarning")).to_be_visible()
        assert page.locator("#saveActivate").is_disabled()
        assert page.locator("#previewProfile").is_disabled()
        page.locator("#strobeConsent").check()
        expect(page.locator("#saveActivate")).to_be_enabled()
        page.locator("#saveActivate").click()
        expect(page.locator("#systemProfile")).to_contain_text("Strobe")
        page.locator("#stopProfile").click()
        expect(page.locator("#serviceState")).to_have_text("Restoration stopped")
        for effect in ["wave","scanner"]:
            page.locator("#profileMode").select_option(effect)
            page.locator("#saveProfile").click()
            expect(page.locator("#savedProfile")).to_contain_text("Color Wave" if effect=="wave" else "Scanner")
        # Simulate an unavailable local server. A health probe must disable writes.
        page.route("**/health", lambda route: route.abort())
        page.evaluate("window.dispatchEvent(new Event('focus'))")
        expect(page.locator("#serverHealth")).to_have_text("Disconnected / status unavailable")
        assert page.locator("#setBrightness").is_disabled()
        page.unroute("**/health")
        page.locator("#refresh").click()
        expect(page.locator("#serverHealth")).to_have_text("Local server connected")
        assert page.locator("#setBrightness").is_enabled()
        assert not errors,errors
        page.screenshot(path="/tmp/allyrgb-desktop.png",full_page=True)
        page.set_viewport_size({"width":400,"height":800})
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        page.screenshot(path="/tmp/allyrgb-mobile.png",full_page=True)
        browser.close()
    print("Interface smoke test passed: status, controls, experimental gate, all power states, responsive layout, cross-origin rejection.")
finally:
    p.terminate()
    p.wait(timeout=5)
    temp.cleanup()
