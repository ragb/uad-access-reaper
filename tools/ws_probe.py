"""Talk to a running Paradise Guitar Studio 2 GUI server the way its own web GUI does.

The plug-in's WebView loads index.html?host=127.0.0.1&port=NNNNN&path=/effect and opens
ws://127.0.0.1:NNNNN. Messages out are text lines: "<action> <path>[?query] [data]", action one
of get / set / post / subscribe. Messages in are JSON objects with at least "path" and "data".

    py tools\\ws_probe.py                         get / and get /effect, log 3 s of replies
    py tools\\ws_probe.py "get /effect/gate_enable"  send these lines instead
    py tools\\ws_probe.py --port 54206 --wait 10 ...

Finds the port by reading the URL of the plug-in's web document through UI Automation.
Writes everything sent and received to captures\\ws-NNN.txt.
"""

import argparse
import json
import os
import re
import sys
import time

import websocket  # websocket-client

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import uia_dump as U  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CAPTURES = os.path.join(ROOT, "captures")


def findGuiUrls():
	"""Return the URL of every Paradise web document in REAPER, via UIA."""
	urls = []
	for top in U.reaperWindows():
		stack = [top]
		while stack:
			h = stack.pop()
			if U.className(h) == "Chrome_RenderWidgetHostHWND":
				try:
					el = U.uia.ElementFromHandle(h)
					doc = U.uia.RawViewWalker.GetFirstChildElement(el)
					while doc:
						v = U.prop(doc, U.P.UIA_ValueValuePropertyId)
						if isinstance(v, str) and "port=" in v:
							urls.append(v)
						doc = U.uia.RawViewWalker.GetNextSiblingElement(doc)
				except Exception as e:
					print("UIA error on 0x%X: %r" % (h, e))
			stack.extend(U.directChildren(h))
	return urls


def nextPath():
	os.makedirs(CAPTURES, exist_ok=True)
	n = 1
	while os.path.exists(os.path.join(CAPTURES, "ws-%03d.txt" % n)):
		n += 1
	return os.path.join(CAPTURES, "ws-%03d.txt" % n)


def getOne(ws, p, timeout=3.0):
	"""Send 'get p' and return the reply whose path is p (other messages are ignored)."""
	ws.send("get " + p)
	deadline = time.time() + timeout
	while time.time() < deadline:
		try:
			msg = json.loads(ws.recv())
		except websocket.WebSocketTimeoutException:
			continue
		except ValueError:
			continue
		if msg.get("path") == p:
			return msg
	return None


def crawl(ws, start, outPath):
	"""Breadth-first 'get' of every node under start. Writes one compact line per node:
	path, then each property as name=value (ro = read_only), then commands if any."""
	queue = [start]
	seen = set()
	nodes = 0
	with open(outPath, "w", encoding="utf-8") as out, \
			open(outPath.replace(".txt", ".json"), "w", encoding="utf-8") as raw:
		while queue:
			p = queue.pop(0)
			if p in seen:
				continue
			seen.add(p)
			msg = getOne(ws, p)
			nodes += 1
			if msg is None:
				out.write("%s  (no reply)\n" % p)
				continue
			raw.write(json.dumps(msg, ensure_ascii=False) + "\n")
			data = msg.get("data") or {}
			if not isinstance(data, dict):
				out.write("%s = %r\n" % (p, data))
				continue
			props = data.get("properties") or {}
			parts = []
			for k, v in props.items():
				if isinstance(v, dict):
					val = v.get("value")
					parts.append("%s=%s%s" % (k, json.dumps(val, ensure_ascii=False), " ro" if v.get("read_only") else ""))
				else:
					parts.append("%s=%s" % (k, json.dumps(v, ensure_ascii=False)))
			out.write("%s | %s\n" % (p, "; ".join(parts)))
			cmds = data.get("commands")
			if cmds:
				out.write("    commands: %s\n" % json.dumps(cmds, ensure_ascii=False))
			for child in data.get("children") or []:
				cp = child.get("path") if isinstance(child, dict) else child
				if cp:
					queue.append(p.rstrip("/") + "/" + cp)
	ws.close()
	print("Crawled %d nodes into %s" % (nodes, outPath))
	return 0


def main():
	ap = argparse.ArgumentParser()
	ap.add_argument("lines", nargs="*", default=["get /", "get /effect"])
	ap.add_argument("--port", type=int)
	ap.add_argument("--wait", type=float, default=3.0, help="seconds to keep reading after last send")
	ap.add_argument("--crawl", metavar="PATH", help="recursively get every node under PATH (read-only)")
	ap.add_argument("--allow-set",action="store_true", help="permit set/post lines (changes the tone!)")
	args = ap.parse_args()

	for line in args.lines:
		if line.split(" ", 1)[0] in ("set", "post") and not args.allow_set:
			print("Refusing %r without --allow-set" % line)
			return 2

	port = args.port
	if not port:
		urls = findGuiUrls()
		for u in urls:
			print("GUI URL:", u)
		ports = [int(m.group(1)) for u in urls for m in [re.search(r"port=(\d+)", u)] if m]
		if not ports:
			print("No Paradise web document found. Is the plug-in window open?")
			return 1
		port = ports[0]

	path = nextPath()
	ws = websocket.create_connection("ws://127.0.0.1:%d" % port, timeout=5)
	ws.settimeout(0.5)
	if args.crawl:
		return crawl(ws, args.crawl, path)
	with open(path, "w", encoding="utf-8") as out:
		out.write("port %d\n" % port)
		for line in args.lines:
			out.write("\n>>> %s\n" % line)
			ws.send(line)
			deadline = time.time() + args.wait
			while time.time() < deadline:
				try:
					msg = ws.recv()
				except websocket.WebSocketTimeoutException:
					continue
				try:
					text = json.dumps(json.loads(msg), indent=1, ensure_ascii=False)
				except Exception:
					text = repr(msg)
				out.write("<<< %s\n" % text)
	ws.close()
	print("Wrote", path, "(%d bytes)" % os.path.getsize(path))
	return 0


if __name__ == "__main__":
	sys.exit(main())
