"""Phase 0 probe: dump what REAPER's windows (and a hosted plug-in editor) expose.

Standalone; runs outside NVDA with an ordinary Python 3 that has comtypes and Pillow.

    py tools\\uia_dump.py                 dump the UIA tree of every REAPER window that looks
                                         like an FX window (title contains FX / VST / Paradise)
    py tools\\uia_dump.py --all           dump the UIA tree of every visible REAPER window
    py tools\\uia_dump.py --hwnd 0x1234   dump one window (and everything under it)
    py tools\\uia_dump.py --title text    dump windows whose title contains text

Every run writes captures\\dump-NNN.txt (next number), plus a PNG of each dumped window
(captures\\dump-NNN-<hwnd>.png) so the developer can match rectangles to the picture.

The text file holds, in this order:
  1. every top-level REAPER window and its whole child-window tree (class, title, handle, rect)
  2. for each dumped window: the full raw-view UI Automation tree, one line per element
  3. for each dumped window: the MSAA (IAccessible) tree, in case UIA is empty
"""

import argparse
import ctypes
import ctypes.wintypes as wt
import datetime
import os
import struct
import sys

import comtypes
import comtypes.client

# Physical pixels everywhere, so UIA rectangles, window rectangles and the PNG all agree.
try:
	ctypes.windll.user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))  # PER_MONITOR_AWARE_V2
except Exception:
	pass

user32 = ctypes.windll.user32
kernel32 = ctypes.windll.kernel32

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CAPTURES = os.path.join(ROOT, "captures")

MAX_ELEMENTS = 20000
MAX_DEPTH = 60

# ---------------------------------------------------------------- windows

EnumProc = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)


def processImage(pid):
	h = kernel32.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
	if not h:
		return ""
	try:
		buf = ctypes.create_unicode_buffer(1024)
		size = wt.DWORD(1024)
		if kernel32.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(size)):
			return buf.value
		return ""
	finally:
		kernel32.CloseHandle(h)


def windowPid(hwnd):
	pid = wt.DWORD()
	user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
	return pid.value


def className(hwnd):
	buf = ctypes.create_unicode_buffer(256)
	user32.GetClassNameW(hwnd, buf, 256)
	return buf.value


def title(hwnd):
	n = user32.GetWindowTextLengthW(hwnd)
	buf = ctypes.create_unicode_buffer(n + 1)
	user32.GetWindowTextW(hwnd, buf, n + 1)
	return buf.value


def rect(hwnd):
	r = wt.RECT()
	user32.GetWindowRect(hwnd, ctypes.byref(r))
	return (r.left, r.top, r.right, r.bottom)


def isVisible(hwnd):
	return bool(user32.IsWindowVisible(hwnd))


def topLevelWindows():
	out = []

	def cb(hwnd, _):
		out.append(hwnd)
		return True

	user32.EnumWindows(EnumProc(cb), 0)
	return out


def directChildren(hwnd):
	"""Immediate children only (EnumChildWindows is recursive, so filter by parent)."""
	out = []

	def cb(child, _):
		if user32.GetAncestor(child, 1) == hwnd:  # GA_PARENT
			out.append(child)
		return True

	user32.EnumChildWindows(hwnd, EnumProc(cb), 0)
	return out


def reaperWindows():
	result = []
	for hwnd in topLevelWindows():
		image = processImage(windowPid(hwnd))
		if os.path.basename(image).lower() == "reaper.exe":
			result.append(hwnd)
	return result


def describeWindow(hwnd):
	l, t, r, b = rect(hwnd)
	return "hwnd=0x%X class=%r title=%r rect=(%d,%d,%d,%d) size=%dx%d visible=%s" % (
		hwnd, className(hwnd), title(hwnd), l, t, r, b, r - l, b - t, isVisible(hwnd))


def writeWindowTree(out, hwnd, depth=0):
	out.write("  " * depth + describeWindow(hwnd) + "\n")
	for child in directChildren(hwnd):
		writeWindowTree(out, child, depth + 1)


# ---------------------------------------------------------------- UIA

comtypes.client.GetModule("UIAutomationCore.dll")
from comtypes.gen import UIAutomationClient as UIAC  # noqa: E402

uia = comtypes.client.CreateObject(UIAC.CUIAutomation, interface=UIAC.IUIAutomation)

CONTROL_TYPES = {
	50000: "Button", 50001: "Calendar", 50002: "CheckBox", 50003: "ComboBox", 50004: "Edit",
	50005: "Hyperlink", 50006: "Image", 50007: "ListItem", 50008: "List", 50009: "Menu",
	50010: "MenuBar", 50011: "MenuItem", 50012: "ProgressBar", 50013: "RadioButton",
	50014: "ScrollBar", 50015: "Slider", 50016: "Spinner", 50017: "StatusBar", 50018: "Tab",
	50019: "TabItem", 50020: "Text", 50021: "ToolBar", 50022: "ToolTip", 50023: "Tree",
	50024: "TreeItem", 50025: "Custom", 50026: "Group", 50027: "Thumb", 50028: "DataGrid",
	50029: "DataItem", 50030: "Document", 50031: "SplitButton", 50032: "Window", 50033: "Pane",
	50034: "Header", 50035: "HeaderItem", 50036: "Table", 50037: "TitleBar", 50038: "Separator",
	50039: "SemanticZoom", 50040: "AppBar",
}

P = UIAC  # property id constants live on the generated module
PATTERN_FLAGS = (
	("Invoke", P.UIA_IsInvokePatternAvailablePropertyId),
	("Toggle", P.UIA_IsTogglePatternAvailablePropertyId),
	("RangeValue", P.UIA_IsRangeValuePatternAvailablePropertyId),
	("Value", P.UIA_IsValuePatternAvailablePropertyId),
	("Selection", P.UIA_IsSelectionPatternAvailablePropertyId),
	("SelectionItem", P.UIA_IsSelectionItemPatternAvailablePropertyId),
	("ExpandCollapse", P.UIA_IsExpandCollapsePatternAvailablePropertyId),
	("Text", P.UIA_IsTextPatternAvailablePropertyId),
	("LegacyIAccessible", P.UIA_IsLegacyIAccessiblePatternAvailablePropertyId),
	("ScrollItem", P.UIA_IsScrollItemPatternAvailablePropertyId),
	("Scroll", P.UIA_IsScrollPatternAvailablePropertyId),
)
TOGGLE_STATES = {0: "Off", 1: "On", 2: "Indeterminate"}
EXPAND_STATES = {0: "Collapsed", 1: "Expanded", 2: "PartiallyExpanded", 3: "LeafNode"}


def prop(el, pid):
	try:
		v = el.GetCurrentPropertyValue(pid)
	except Exception as e:
		return "<err %s>" % type(e).__name__
	return v


def fmtRect(v):
	try:
		l, t, w, h = (int(x) for x in v)
		return "(%d,%d,%d,%d) %dx%d" % (l, t, l + w, t + h, w, h)
	except Exception:
		return repr(v)


def describeElement(el):
	ct = prop(el, P.UIA_ControlTypePropertyId)
	parts = ["%s" % CONTROL_TYPES.get(ct, ct)]
	for label, pid in (
		("Name", P.UIA_NamePropertyId),
		("HelpText", P.UIA_HelpTextPropertyId),
		("AutomationId", P.UIA_AutomationIdPropertyId),
		("ClassName", P.UIA_ClassNamePropertyId),
		("LocalizedType", P.UIA_LocalizedControlTypePropertyId),
		("Framework", P.UIA_FrameworkIdPropertyId),
	):
		v = prop(el, pid)
		if v not in ("", None):
			parts.append("%s=%r" % (label, v))
	parts.append("rect=%s" % fmtRect(prop(el, P.UIA_BoundingRectanglePropertyId)))
	parts.append("focusable=%s" % prop(el, P.UIA_IsKeyboardFocusablePropertyId))
	if prop(el, P.UIA_HasKeyboardFocusPropertyId) is True:
		parts.append("HASFOCUS")
	if prop(el, P.UIA_IsEnabledPropertyId) is False:
		parts.append("disabled")
	if prop(el, P.UIA_IsOffscreenPropertyId) is True:
		parts.append("offscreen")
	hwnd = prop(el, P.UIA_NativeWindowHandlePropertyId)
	if hwnd:
		parts.append("hwnd=0x%X" % hwnd)
	patterns = [name for name, pid in PATTERN_FLAGS if prop(el, pid) is True]
	parts.append("patterns=[%s]" % ",".join(patterns))
	if "RangeValue" in patterns:
		parts.append("range=%s min=%s max=%s small=%s large=%s readonly=%s" % (
			prop(el, P.UIA_RangeValueValuePropertyId), prop(el, P.UIA_RangeValueMinimumPropertyId),
			prop(el, P.UIA_RangeValueMaximumPropertyId), prop(el, P.UIA_RangeValueSmallChangePropertyId),
			prop(el, P.UIA_RangeValueLargeChangePropertyId), prop(el, P.UIA_RangeValueIsReadOnlyPropertyId)))
	if "Value" in patterns:
		parts.append("value=%r" % prop(el, P.UIA_ValueValuePropertyId))
	if "Toggle" in patterns:
		parts.append("toggle=%s" % TOGGLE_STATES.get(prop(el, P.UIA_ToggleToggleStatePropertyId), "?"))
	if "ExpandCollapse" in patterns:
		parts.append("expand=%s" % EXPAND_STATES.get(prop(el, P.UIA_ExpandCollapseExpandCollapseStatePropertyId), "?"))
	if "SelectionItem" in patterns:
		parts.append("selected=%s" % prop(el, P.UIA_SelectionItemIsSelectedPropertyId))
	if "LegacyIAccessible" in patterns:
		parts.append("legacyRole=%s legacyName=%r legacyValue=%r legacyState=0x%X" % (
			prop(el, P.UIA_LegacyIAccessibleRolePropertyId), prop(el, P.UIA_LegacyIAccessibleNamePropertyId),
			prop(el, P.UIA_LegacyIAccessibleValuePropertyId), prop(el, P.UIA_LegacyIAccessibleStatePropertyId) or 0))
	parts.append("provider=%r" % prop(el, P.UIA_ProviderDescriptionPropertyId))
	return " ".join(str(p) for p in parts)


def writeUiaTree(out, hwnd):
	try:
		root = uia.ElementFromHandle(hwnd)
	except Exception as e:
		out.write("  ElementFromHandle failed: %r\n" % (e,))
		return 0
	walker = uia.RawViewWalker
	count = [0]
	stats = {}

	def walk(el, depth):
		if count[0] >= MAX_ELEMENTS:
			return
		count[0] += 1
		line = describeElement(el)
		stats[line.split(" ", 1)[0]] = stats.get(line.split(" ", 1)[0], 0) + 1
		out.write("  " + ". " * depth + "[%d] " % count[0] + line + "\n")
		if depth >= MAX_DEPTH:
			out.write("  " + ". " * (depth + 1) + "(depth limit)\n")
			return
		try:
			child = walker.GetFirstChildElement(el)
		except Exception as e:
			out.write("  " + ". " * (depth + 1) + "GetFirstChild failed: %r\n" % (e,))
			return
		while child:
			walk(child, depth + 1)
			try:
				child = walker.GetNextSiblingElement(child)
			except Exception:
				break

	walk(root, 0)
	if count[0] >= MAX_ELEMENTS:
		out.write("  (stopped at %d elements)\n" % MAX_ELEMENTS)
	out.write("  UIA summary: %d elements; by type: %s\n" % (
		count[0], ", ".join("%s=%d" % kv for kv in sorted(stats.items(), key=lambda kv: -kv[1]))))
	return count[0]


# ---------------------------------------------------------------- MSAA

comtypes.client.GetModule("oleacc.dll")
from comtypes.gen.Accessibility import IAccessible  # noqa: E402

oleacc = ctypes.oledll.oleacc
OBJID_CLIENT = -4
MSAA_ROLES = {
	9: "window", 10: "client", 12: "menuitem", 16: "pane", 20: "grouping", 30: "link", 33: "list",
	34: "listitem", 41: "statictext", 42: "text", 43: "pushbutton", 44: "checkbutton",
	45: "radiobutton", 46: "combobox", 48: "progressbar", 51: "slider", 52: "spinbutton",
	57: "buttonmenu", 62: "splitbutton",
}


def msaaFromWindow(hwnd):
	ptr = ctypes.POINTER(IAccessible)()
	oleacc.AccessibleObjectFromWindow(hwnd, ctypes.c_long(OBJID_CLIENT), ctypes.byref(IAccessible._iid_), ctypes.byref(ptr))
	return ptr


def msaaChildren(acc):
	n = acc.accChildCount
	if not n:
		return []
	arr = (comtypes.automation.VARIANT * n)()
	got = ctypes.c_long()
	oleacc.AccessibleChildren(acc, 0, n, arr, ctypes.byref(got))
	out = []
	for i in range(got.value):
		v = arr[i].value
		if isinstance(v, int):
			out.append((acc, v))
		else:
			try:
				out.append((v.QueryInterface(IAccessible), 0))
			except Exception:
				pass
	return out


def describeMsaa(acc, child):
	def safe(fn):
		try:
			return fn()
		except Exception as e:
			return "<err %s>" % type(e).__name__
	role = safe(lambda: acc.accRole(child))
	loc = safe(lambda: acc.accLocation(child))
	return "role=%s name=%r value=%r desc=%r state=%s loc=%s children=%s" % (
		MSAA_ROLES.get(role, role) if isinstance(role, int) else role,
		safe(lambda: acc.accName(child)), safe(lambda: acc.accValue(child)),
		safe(lambda: acc.accDescription(child)), safe(lambda: hex(acc.accState(child))),
		loc, safe(lambda: acc.accChildCount) if child == 0 else 0)


def writeMsaaTree(out, hwnd):
	try:
		root = msaaFromWindow(hwnd)
	except Exception as e:
		out.write("  AccessibleObjectFromWindow failed: %r\n" % (e,))
		return 0
	count = [0]

	def walk(acc, child, depth):
		if count[0] >= 3000 or depth > 30:
			return
		count[0] += 1
		out.write("  " + ". " * depth + "[%d] " % count[0] + describeMsaa(acc, child) + "\n")
		if child == 0:
			try:
				kids = msaaChildren(acc)
			except Exception as e:
				out.write("  " + ". " * (depth + 1) + "AccessibleChildren failed: %r\n" % (e,))
				return
			for a, c in kids:
				walk(a, c, depth + 1)

	walk(root, 0, 0)
	out.write("  MSAA summary: %d objects\n" % count[0])
	return count[0]


# ---------------------------------------------------------------- picture

def savePicture(hwnd, path):
	"""PrintWindow with PW_RENDERFULLCONTENT, so windows lying on top don't spoil the picture."""
	try:
		from PIL import Image
		gdi32 = ctypes.windll.gdi32
		l, t, r, b = rect(hwnd)
		w, h = r - l, b - t
		if w < 2 or h < 2:
			return False
		hdcWin = user32.GetWindowDC(hwnd)
		hdc = gdi32.CreateCompatibleDC(hdcWin)
		bmp = gdi32.CreateCompatibleBitmap(hdcWin, w, h)
		gdi32.SelectObject(hdc, bmp)
		user32.PrintWindow(hwnd, hdc, 2)
		header = struct.pack("<IiiHHIIiiII", 40, w, -h, 1, 32, 0, 0, 0, 0, 0, 0)
		buf = ctypes.create_string_buffer(w * h * 4)
		gdi32.GetDIBits(hdc, bmp, 0, h, buf, header, 0)
		gdi32.DeleteObject(bmp)
		gdi32.DeleteDC(hdc)
		user32.ReleaseDC(hwnd, hdcWin)
		Image.frombuffer("RGB", (w, h), buf.raw, "raw", "BGRX", 0, 1).save(path)
		return True
	except Exception as e:
		print("picture failed:", e)
		return False


# ---------------------------------------------------------------- main

def nextNumber():
	os.makedirs(CAPTURES, exist_ok=True)
	n = 0
	for name in os.listdir(CAPTURES):
		if name.startswith("dump-") and name[5:8].isdigit():
			n = max(n, int(name[5:8]))
	return n + 1


def looksLikeFx(hwnd):
	t = title(hwnd).lower()
	return any(k in t for k in ("fx", "vst", "paradise", "uad"))


def main():
	ap = argparse.ArgumentParser()
	ap.add_argument("--all", action="store_true")
	ap.add_argument("--hwnd")
	ap.add_argument("--title")
	ap.add_argument("--no-msaa", action="store_true")
	args = ap.parse_args()

	tops = reaperWindows()
	if not tops:
		print("No reaper.exe windows found. Is REAPER running?")
		return 1

	if args.hwnd:
		targets = [int(args.hwnd, 0)]
	elif args.title:
		targets = [h for h in tops if args.title.lower() in title(h).lower()]
	elif args.all:
		targets = [h for h in tops if isVisible(h)]
	else:
		targets = [h for h in tops if isVisible(h) and looksLikeFx(h)]

	n = nextNumber()
	path = os.path.join(CAPTURES, "dump-%03d.txt" % n)
	with open(path, "w", encoding="utf-8") as out:
		out.write("dump-%03d  %s\n\n" % (n, datetime.datetime.now().isoformat(timespec="seconds")))
		out.write("== 1. REAPER window tree (%d top-level windows) ==\n" % len(tops))
		for h in tops:
			if isVisible(h):
				writeWindowTree(out, h)
		hidden = [h for h in tops if not isVisible(h)]
		out.write("(%d hidden top-level REAPER windows not expanded: %s)\n\n" % (
			len(hidden), ", ".join("0x%X %r" % (h, className(h)) for h in hidden)))

		if not targets:
			out.write("No window matched; nothing dumped. Use --all, --title or --hwnd.\n")
		summary = []
		for h in targets:
			out.write("== 2. UIA raw tree for %s ==\n" % describeWindow(h))
			nu = writeUiaTree(out, h)
			nm = 0
			if not args.no_msaa:
				out.write("\n== 3. MSAA tree for 0x%X ==\n" % h)
				nm = writeMsaaTree(out, h)
				# The plug-in usually draws into a child window; probe each child directly too.
				for child in directChildren(h):
					out.write("\n== 3b. MSAA tree for child %s ==\n" % describeWindow(child))
					writeMsaaTree(out, child)
			pic = os.path.join(CAPTURES, "dump-%03d-%X.png" % (n, h))
			hasPic = savePicture(h, pic)
			out.write("\npicture: %s\n\n" % (os.path.basename(pic) if hasPic else "none"))
			summary.append("0x%X %r: %d UIA elements, %d MSAA objects" % (h, title(h), nu, nm))

	print("Wrote", path)
	for line in summary:
		print("  " + line)
	return 0


if __name__ == "__main__":
	sys.exit(main())
