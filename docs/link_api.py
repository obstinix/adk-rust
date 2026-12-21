"""Links the API names in the guides to their entry in the API reference.

The first time a page mentions `Runner`, `Runner::run` or `Error::Timeout` in
running text, the name becomes a link. The names are read from the headings of
docs/reference/api/, so only items that exist are linked.
"""

import pathlib
import posixpath
import re

ENTRY = re.compile(r'(?:^#{2,3} `[^`]+` \{ #|^<span id=")([\w.]+)(?: \}|">)', re.M)
# Fenced code, headings, raw HTML and existing links are left alone.
SKIP = re.compile(r"^(?:[ >]*```.*?^[ >]*```|#.*?$|<[^\n]*$)|\[(?:[^\[\]]|\[[^\]]*\])*\]\([^)]*\)|(?<!`)`[^`\n]+`(?!`)", re.M | re.S)

entries = {}


def on_config(config):
    entries.clear()
    twice = set()
    for path in sorted(pathlib.Path(config["docs_dir"], "reference", "api").glob("*.md")):
        for anchor in ENTRY.findall(path.read_text(encoding="utf-8")):
            name = anchor.replace(".", "::")
            if name in entries:
                twice.add(name)
            entries[name] = f"reference/api/{path.name}#{anchor}"
    for name in twice | {"Result"}:
        entries.pop(name, None)


def on_page_markdown(markdown, page, **_):
    here = page.file.src_uri
    if here.startswith("reference/api/"):
        page.edit_url = None  # generated: edit the comments in src/ instead
        return None
    if here == "index.md":
        return None
    seen = set()

    def link(match):
        text = match[0]
        if not text.startswith("`") or text.startswith("```"):
            return text
        name = re.sub(r"\(.*\)$", "", text.strip("`"))
        name = re.sub(r"^(?:adkit::)?(?:[a-z_0-9]+::)*(?=[A-Z])", "", name)
        if name not in entries or name in seen:
            return text
        seen.add(name)
        return f"[{text}]({posixpath.relpath(entries[name], posixpath.dirname(here) or '.')})"

    return SKIP.sub(link, markdown)
