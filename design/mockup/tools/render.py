"""Render design/mockup/source/*.dc.html into static screens/ and png/.

Usage: python design/mockup/tools/render.py
Needs Microsoft Edge or Chrome (set BROWSER to its path if not found). Fonts load from Google Fonts.
The board scripts run only inside the headless browser, under a content security policy.
"""

import json
import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCE, SCREENS, PNG = ROOT / "source", ROOT / "screens", ROOT / "png"
CSP = (
    "default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval'; "
    "style-src 'unsafe-inline' https://fonts.googleapis.com; font-src https://fonts.gstatic.com"
)

EXPAND = r"""
const data = JSON.parse(document.getElementById('data').textContent);
class DCLogic {
  constructor(props) { this.props = props || {}; this.state = {}; }
  setState() {}
}
const errors = [];
try {
  const Component = new Function('DCLogic', data.logic + '\nreturn Component;')(DCLogic);
  const values = new Component({}).renderVals();
  const HOLE = /\{\{\s*([^}]+?)\s*\}\}/g;
  const lookup = (path, scope) => {
    if (path === 'true' || path === 'false') return path === 'true';
    if (/^-?\d+(\.\d+)?$/.test(path)) return Number(path);
    const found = path.split('.').reduce((v, key) => (v == null ? v : v[key]), scope);
    if (found === undefined) errors.push('unresolved ' + path);
    return found;
  };
  const whole = (text, scope) => lookup(text.replace(/^\s*\{\{|\}\}\s*$/g, '').trim(), scope);
  const fill = (text, scope) => text.replace(HOLE, (_, path) => String(lookup(path, scope) ?? ''));
  const walk = (node, scope) => {
    for (const child of [...node.childNodes]) {
      if (child.nodeType === Node.TEXT_NODE) {
        if (child.data.includes('{{')) child.data = fill(child.data, scope);
        continue;
      }
      if (child.nodeType !== Node.ELEMENT_NODE) continue;
      const tag = child.localName;
      if (tag === 'sc-for' || tag === 'sc-if') {
        let rounds = [];
        if (tag === 'sc-for') {
          const name = child.getAttribute('as');
          rounds = (whole(child.getAttribute('list'), scope) || [])
            .map((item, i) => ({ ...scope, [name]: item, $index: i }));
        } else if (whole(child.getAttribute('value'), scope)) {
          rounds = [scope];
        }
        for (const inner of rounds) {
          const copy = child.cloneNode(true);
          walk(copy, inner);
          while (copy.firstChild) node.insertBefore(copy.firstChild, child);
        }
        child.remove();
        continue;
      }
      for (const attr of [...child.attributes]) {
        if (attr.name.startsWith('on') || attr.name.startsWith('hint-')) child.removeAttribute(attr.name);
        else if (attr.value.includes('{{')) attr.value = fill(attr.value, scope);
      }
      if (tag === 'svg') {
        const d = [...child.querySelectorAll('path')].map((p) => p.getAttribute('d')).join(' ');
        if (data.icons[d]) child.setAttribute('data-icon', data.icons[d]);
      }
      walk(child, scope);
    }
  };
  const template = document.createElement('template');
  template.innerHTML = data.markup;
  walk(template.content, values);
  // Name icons whose paths are bound from data (the Foundations icon grid).
  for (const svg of template.content.querySelectorAll('svg:not([data-icon])')) {
    const d = [...svg.querySelectorAll('path')].map((p) => p.getAttribute('d')).join(' ');
    if (data.icons[d]) svg.setAttribute('data-icon', data.icons[d]);
  }
  const helmet = template.content.querySelector('helmet');
  const head = helmet ? helmet.innerHTML.trim() : '';
  helmet?.remove();
  const holder = document.createElement('div');
  holder.append(template.content);
  const page = '<!doctype html>\n<html lang="en">\n<head>\n<meta charset="utf-8">\n<title>' + data.title +
    '</title>\n' + head + '\n</head>\n<body>\n' + holder.innerHTML.trim() + '\n</body>\n</html>\n';
  document.body.textContent = btoa(unescape(encodeURIComponent(JSON.stringify({ page, errors }))));
} catch (error) {
  document.body.textContent = btoa(unescape(encodeURIComponent(JSON.stringify({ page: '', errors: [String(error)] }))));
}
"""


def browser():
    candidates = [os.environ.get("BROWSER")]
    for base in (os.environ.get("ProgramFiles(x86)"), os.environ.get("ProgramFiles")):
        if base:
            candidates += [base + r"\Microsoft\Edge\Application\msedge.exe",
                           base + r"\Google\Chrome\Application\chrome.exe"]
    candidates.append("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    candidates += [shutil.which(n) for n in ("google-chrome", "chromium", "microsoft-edge")]
    for path in candidates:
        if path and Path(path).is_file():
            return path
    raise SystemExit("No Edge or Chrome found; set BROWSER.")


def run(exe, profile, *args):
    return subprocess.run(
        [exe, "--headless=new", "--disable-gpu", "--no-first-run", f"--user-data-dir={profile}",
         "--hide-scrollbars", "--virtual-time-budget=10000", *args],
        capture_output=True, text=True, encoding="utf-8", timeout=120, check=True,
    ).stdout


# The Foundations board's labels that differ from Solar's file names.
SOLAR_NAMES = {
    "chevron": "alt-arrow-down", "clock": "clock-circle", "danger": "danger-circle", "search": "magnifier",
    "trash": "trash-bin-2", "panel-close": "panel-left-close", "panel-open": "panel-left-open",
}


def icon_names():
    """Map each icon's joined path data to its name, from the Foundations board's icon list."""
    text = (SOURCE / "Foundations.dc.html").read_text(encoding="utf-8")
    names = {}
    for name, paths in re.findall(r"""\[\s*['"]([a-z0-9 ]+)['"]\s*,\s*\[((?:\s*['"][Mm][^'"]*['"]\s*,?)+)\]""", text):
        joined = " ".join(re.findall(r"""['"]([^'"]+)['"]""", paths))
        name = name.replace(" ", "-")
        # The board calls two icons "folder"; the open one starts here.
        if name == "folder" and joined.startswith("M20 11.5"):
            name = "folder-open"
        names[joined] = SOLAR_NAMES.get(name, name)
    return names


def content_height(exe, temp, screen, width, height):
    probe = Path(temp, "probe.html")
    probe.write_text(
        f'<!doctype html><body><iframe id="f" src="{screen.as_uri()}" '
        f'style="border:0;width:{width}px;height:{height}px"></iframe><script>f.onload=()=>setTimeout(()=>'
        '{document.title="H"+f.contentDocument.documentElement.scrollHeight},500)</script>',
        encoding="utf-8",
    )
    dom = run(exe, Path(temp, "profile"), "--allow-file-access-from-files", "--dump-dom", probe.as_uri())
    return int(re.search(r"<title>H(\d+)</title>", dom).group(1))


def main():
    canvas = json.loads((SOURCE / "canvas.json").read_text(encoding="utf-8"))
    SCREENS.mkdir(exist_ok=True)
    PNG.mkdir(exist_ok=True)
    exe, icons, failed = browser(), icon_names(), []
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as temp:
        for file in canvas["order"]:
            board, stem = canvas["boards"][file], file.removesuffix(".dc.html")
            source = (SOURCE / file).read_text(encoding="utf-8")
            data = {
                "markup": re.search(r"<x-dc>(.*)</x-dc>", source, re.S).group(1),
                "logic": re.search(r"<script type=\"text/x-dc\"[^>]*>(.*?)</script>", source, re.S).group(1),
                "title": re.search(r"<title>(.*?)</title>", source, re.S).group(1),
                "icons": icons,
            }
            payload = json.dumps(data).replace("<", "\\u003c")
            harness = Path(temp, stem + ".html")
            harness.write_text(
                f'<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="{CSP}">'
                f'<body><script id="data" type="application/json">{payload}</script><script>{EXPAND}</script>',
                encoding="utf-8",
            )
            dom = run(exe, Path(temp, "profile"), "--dump-dom", harness.as_uri())
            encoded = re.search(r"<body>([A-Za-z0-9+/=]+)</body>", dom).group(1)
            result = json.loads(__import__("base64").b64decode(encoded).decode("utf-8"))
            if result["errors"] or "{{" in result["page"]:
                failed.append((file, sorted(set(result["errors"])) or ["leftover {{"]))
                continue
            screen = SCREENS / f"{stem}.html"
            screen.write_text(result["page"], encoding="utf-8", newline="\n")
            width, height = board["w"], board["h"]
            if board.get("expand") == "fill":
                height = max(height, content_height(exe, temp, screen, width, height))
            shot = PNG / f"{stem}.png"
            target = screen
            # Headless windows have a minimum width, so frame narrow boards and crop with the window height.
            if width < 600:
                target = Path(temp, stem + ".frame.html")
                target.write_text(
                    f'<!doctype html><body style="margin:0"><iframe src="{screen.as_uri()}" '
                    f'style="display:block;border:0;width:{width}px;height:{height}px"></iframe>',
                    encoding="utf-8",
                )
            run(exe, Path(temp, "profile"), f"--screenshot={shot}", f"--window-size={width},{height}",
                "--force-device-scale-factor=1", "--allow-file-access-from-files", target.as_uri())
            print(f"{stem}: {width}x{height}")
    if failed:
        raise SystemExit(f"Failed: {failed}")
    print(f"Rendered {len(canvas['order'])} boards.")


if __name__ == "__main__":
    main()
