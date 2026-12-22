"""Fails a strict build when a link on a built page leads nowhere.

MkDocs checks links written in Markdown but not those in raw HTML, such as the
home page's, or in templates.
"""

import logging
import pathlib
import re
from urllib.parse import unquote, urljoin, urlsplit

log = logging.getLogger("mkdocs.hooks.check_links")
HREF = re.compile(r"<a\s[^>]*?href=\"?([^\"\s>]+)")


def on_post_build(config):
    site = pathlib.Path(config["site_dir"])
    root = "http://site/"
    for page in site.rglob("*.html"):
        if page.name == "404.html" or site / "api" in page.parents:
            continue
        here = page.relative_to(site).as_posix()
        for href in sorted(set(HREF.findall(page.read_text(encoding="utf-8")))):
            url = urljoin(root + here, href)
            if not url.startswith(root):
                continue
            target = site / unquote(urlsplit(url).path).lstrip("/")
            if not (target / "index.html" if target.is_dir() else target).is_file():
                log.warning("%s links to %s, which is not in the site", here, href)
