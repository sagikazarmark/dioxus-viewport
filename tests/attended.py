"""Loopback-only manual tour, Firefox smoke and offline observation checker."""
import functools
import hashlib
import http.server
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import threading
import time
import urllib.request

root = Path("demo/target/wgpu/public").resolve()
fields = ["utc","revision","bundle_sha256","os","compositor","browser_version",
          "backend","adapter_driver","monitor_mode","refresh_hz","vrr","dpr",
          "power_and_load","keyboard","touch","screen_reader","contrast_motion",
          "loss_retry","picking","presentation_method","missed_frames","consent",
          "attended_minutes","trace_sha256","review","result"]

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def bundle():
    files = sorted(p for p in root.rglob("*") if p.is_file())
    if not (root/"index.html").is_file() or any(not p.resolve().is_relative_to(root) for p in files):
        sys.exit("Build a local bundle first; links outside it are forbidden")
    return hashlib.sha256("".join(f"{p.relative_to(root)}:{digest(p)}\n" for p in files).encode()).hexdigest()

def check(card,trace,revision):
    data=json.loads(Path(card).read_text())
    if any(not str(data.get(k,"")).strip() or data.get(k) is None for k in fields):
        sys.exit("Incomplete observation")
    if (not re.fullmatch("[0-9a-f]{40}",revision) or data["revision"]!=revision or
        data["bundle_sha256"]!=bundle() or not Path(trace).stat().st_size or
        data["trace_sha256"]!=digest(Path(trace))):
        sys.exit("Missing evidence or revision, bundle or trace mismatch")
    if (data["result"]!="pass" or data["consent"]!="yes" or
        not 0<float(data["refresh_hz"])<1000 or not 0<float(data["dpr"])<=10 or
        not 30<=float(data["attended_minutes"])<1440 or int(data["missed_frames"])<0 or
        re.search("virtual|remote|xvfb|swiftshader|llvmpipe|headless",str(data),re.I)):
        sys.exit("HOLD: inspect observations and eligibility")
    print("Record present; human review of observations, platform and trace still required")

def firefox(url):
    driver=subprocess.Popen([os.environ.get("GECKODRIVER","geckodriver"),"--port","0"],
                            stdout=subprocess.PIPE,text=True)
    session=None
    try:
        address=next(m[1] for line in driver.stdout if (m:=re.search(r"Listening on (127\.0\.0\.1:\d+)",line)))
        def request(path,payload=None):
            req=urllib.request.Request("http://"+address+"/session"+path,
                data=json.dumps(payload).encode() if payload else None,
                headers={"Content-Type":"application/json"},method="POST" if payload else "DELETE")
            return json.load(urllib.request.urlopen(req,timeout=35))["value"]
        options={"binary":os.environ["FIREFOX"],"prefs":{
            "dom.webgpu.enabled":False,"browser.shell.checkDefaultBrowser":False,
            "datareporting.healthreport.uploadEnabled":False,"network.captive-portal-service.enabled":False}}
        s=request("",{"capabilities":{"alwaysMatch":{"browserName":"firefox","moz:firefoxOptions":options}}})
        session="/"+s["sessionId"]
        print("Firefox",s["capabilities"]["browserVersion"],flush=True)
        request(session+"/url",{"url":url})
        def run(script):
            return request(session+"/execute/sync",{"script":script,"args":[]})
        deadline=time.monotonic()+25
        while time.monotonic()<deadline:
            status=run("""return {errors:[...document.querySelectorAll('[role=alert]')].map(e=>e.innerText),
                adapters:[...document.querySelectorAll('section small')].map(e=>e.title),
                views:document.querySelectorAll('section [data-handle=tx]').length}""")
            if status["errors"] or (status["views"]==3 and len(status["adapters"])==3
                                    and all(status["adapters"])):
                break
            time.sleep(.15)
        print(status)
        if status["errors"] or len(status["adapters"])!=3 or status["views"]!=3 or not all(
                a.startswith("WebGL2") for a in status["adapters"]):
            sys.exit("No usable WebGL2 viewer")
        # Verify the orbit actually changes the first viewport's projected axes.
        axes = """return [...document.querySelectorAll('section:first-child line[x1="50"][y1="50"]')]
                      .map(line => [line.getAttribute('x2'), line.getAttribute('y2')]);"""
        before = run(axes)
        if len(before) != 3:
            sys.exit("Missing viewport axes")
        run("document.querySelector('canvas').focus();document.querySelector('canvas').dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight',bubbles:true}));")
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            after = run(axes)
            if len(after) == 3 and after != before:
                break
            time.sleep(.1)
        else:
            sys.exit("Viewport did not respond to orbit key")
        print("Mounted three WebGL2 views and verified keyboard orbit")
    finally:
        try:
            if session:
                request(session)
        finally:
            driver.terminate()
            driver.wait(timeout=10)

if __name__=="__main__":
    mode=sys.argv[1]
    if mode=="blank":
        print(json.dumps(dict.fromkeys(fields,""),indent=2))
    elif mode=="check":
        check(*sys.argv[2:])
    elif mode in ("serve","firefox"):
        print("bundle_sha256",bundle(),flush=True)
        handler=functools.partial(http.server.SimpleHTTPRequestHandler,directory=str(root))
        with http.server.ThreadingHTTPServer(("127.0.0.1",0),handler) as server:
            url=f"http://127.0.0.1:{server.server_port}/"
            print(url,flush=True)
            if mode=="serve":
                server.serve_forever()
            else:
                threading.Thread(target=server.serve_forever,daemon=True).start()
                firefox(url)
    else:
        sys.exit("Expected blank, check, serve or firefox")
