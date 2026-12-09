"""Render the user guide (docs/en/readme.md) as a single HTML page.

    py tools\\build_guide.py OUTPUT.html

Used by the installer build (it ships readme.html) and by CI, which publishes the page on
GitHub Pages, as OSARA does with its readme (ci/buildSite). Needs the "markdown" package
(tools\\requirements.txt).
"""
import html, os, sys
import markdown

REPO = "https://github.com/ragb/uad-access-reaper"
TITLE = "UAD Access for REAPER: user guide"

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(root, "dist", "readme.html")

text = open(os.path.join(root, "docs", "en", "readme.md"), encoding="utf-8").read()
# "toc" gives each heading an id, so sections can be linked to.
body = markdown.markdown(text, extensions=["toc", "sane_lists"])

page = f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{html.escape(TITLE)}</title>
<style>
:root {{ color-scheme: light dark; }}
body {{ font-family: system-ui, "Segoe UI", sans-serif; line-height: 1.55; max-width: 46rem;
       margin: 0 auto; padding: 1rem 1rem 3rem; }}
nav {{ margin-bottom: 1.5rem; }}
code {{ font-family: Consolas, monospace; }}
</style>
</head>
<body>
<nav aria-label="Project links">
<p><a href="{REPO}/releases">Download UAD Access</a> &middot; <a href="{REPO}">Source code</a> &middot; <a href="{REPO}/issues">Report a problem</a></p>
</nav>
<main>
{body}
</main>
</body>
</html>
"""
os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
with open(out, "w", encoding="utf-8", newline="\n") as f:
    f.write(page)
print("User guide:", out)
