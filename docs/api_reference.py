"""Writes docs/reference/api/*.md from rustdoc's JSON, one page per module.

The pages hold every public item with its real signature, fields, variants,
methods and documentation comments, so the site's search and cross links reach
them. Nothing in them is written by hand: change the doc comments in src/.

    RUSTC_BOOTSTRAP=1 cargo rustdoc --lib --all-features -- \
        -Z unstable-options --output-format json
    python docs/api_reference.py            # writes the pages
    python docs/api_reference.py --check    # fails if they are out of date

rustdoc's JSON format changes between compilers; the pages are made with
FORMAT, which is Rust 1.97's.
"""

import html
import json
import pathlib
import re
import sys

FORMAT = 57
ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "docs" / "reference" / "api"
SOURCE = "https://github.com/obstinix/adk-rust/blob/main/"
RUSTDOC = "https://obstinix.github.io/adk-rust/api/"

# The order of the pages, and the guides that explain each module.
GUIDES = {
    "agent": [("Agents", "agents/index.md"), ("LLM agents", "agents/llm-agents.md"), ("Callbacks", "agents/callbacks.md"), ("Workflow agents", "agents/workflow-agents.md"), ("Custom agents", "agents/custom-agents.md")],
    "runner": [("Runner", "runtime/index.md"), ("Streaming and cancellation", "runtime/streaming.md")],
    "session": [("Sessions", "sessions/index.md"), ("Events", "sessions/events.md"), ("State", "sessions/state.md"), ("Persistent sessions", "sessions/persistence.md")],
    "types": [("Messages and content", "sessions/events.md#content-and-parts")],
    "tool": [("Tools", "tools/index.md"), ("Function tools", "tools/function-tools.md"), ("Approval and long-running tools", "tools/confirmation.md"), ("Built-in tools", "tools/built-in-tools.md")],
    "model": [("Models", "models/index.md"), ("Custom models", "models/custom.md")],
    "model::gemini": [("Gemini and Vertex AI", "models/gemini.md")],
    "model::openai": [("OpenAI and compatible APIs", "models/openai.md")],
    "model::anthropic": [("Claude", "models/claude.md")],
    "graph": [("Graph workflows", "graphs/index.md"), ("Routing", "graphs/routing.md"), ("Fan-out and joins", "graphs/fan-out-and-joins.md"), ("Retries and timeouts", "graphs/retries-and-timeouts.md"), ("Human input", "graphs/human-input.md")],
    "artifact": [("Artifacts", "sessions/artifacts.md")],
    "memory": [("Memory", "sessions/memory.md")],
    "compaction": [("Compaction", "sessions/compaction.md")],
    "plugin": [("Plugins", "runtime/plugins.md")],
    "mcp": [("MCP tools", "tools/mcp.md")],
    "a2a": [("Agent2Agent", "integrations/a2a.md")],
    "evaluation": [("Evaluation", "testing/evaluation.md")],
    "testing": [("Testing agents", "testing/index.md")],
    "telemetry": [("Observability", "runtime/observability.md")],
    "telemetry::otel": [("OpenTelemetry export", "runtime/observability.md#opentelemetry-export")],
    "platform": [("Reproducible event logs", "testing/index.md#reproducible-event-logs")],
    "error": [("Errors", "reference/errors.md")],
    "prelude": [],
}
# Items re-exported by several modules: the one whose page describes them.
HOME = {"RetryPolicy": "model"}
# Files behind a feature whose private `mod` line rustdoc's JSON leaves out.
FILE_FEATURES = {"src/artifact/file.rs": ["file-artifacts"], "src/session/sql.rs": ["sqlite", "postgres"], "src/model/gemini.rs": ["gemini"]}

doc = json.loads((ROOT / "target" / "doc" / "adkit.json").read_text(encoding="utf-8"))
if doc["format_version"] != FORMAT:
    sys.exit(f"rustdoc JSON format {doc['format_version']}, expected {FORMAT}: use the toolchain CI uses")
index, paths = doc["index"], doc["paths"]


def item(i):
    return index.get(str(i))


def kind(x):
    return next(iter(x["inner"]))


def inner(x):
    return x["inner"][kind(x)]


def filename(x):
    return x["span"]["filename"].replace("\\", "/")


# ---- Types as Rust source ---------------------------------------------------


def path_text(p, link):
    name = p.get("path") or p.get("name")
    name = name.replace("$crate::", "").split("::")[-1]
    return link(name, p.get("id")) + args_text(p.get("args"), link)


def args_text(args, link):
    if not args:
        return ""
    if "parenthesized" in args:
        a = args["parenthesized"]
        out = f"({', '.join(ty(t, link) for t in a['inputs'])})"
        return out + (f" -> {ty(a['output'], link)}" if a.get("output") else "")
    a = args["angle_bracketed"]
    parts = []
    for one in a["args"]:
        if one == "infer":
            parts.append("_")
        elif "type" in one:
            parts.append(ty(one["type"], link))
        elif "lifetime" in one:
            parts.append(one["lifetime"])
        else:
            parts.append(one["const"]["expr"])
    for c in a.get("constraints", []):
        binding = c["binding"]
        if "equality" in binding:
            term = binding["equality"]
            parts.append(f"{c['name']} = {ty(term['type'], link) if 'type' in term else term['constant']['expr']}")
        else:
            parts.append(f"{c['name']}: {bounds(binding['constraint'], link)}")
    return f"<{', '.join(parts)}>" if parts else ""


def bounds(bs, link):
    out = []
    for b in bs:
        if "trait_bound" in b:
            t = b["trait_bound"]
            hrtb = [g["name"] for g in t.get("generic_params", [])]
            out.append((f"for<{', '.join(hrtb)}> " if hrtb else "") + ("?" if t["modifier"] == "maybe" else "") + path_text(t["trait"], link))
        elif "outlives" in b:
            out.append(b["outlives"])
    return " + ".join(out)


def ty(t, link):
    k, v = next(iter(t.items())) if isinstance(t, dict) else (t, None)
    if k == "resolved_path":
        return path_text(v, link)
    if k in ("generic", "primitive"):
        return "!" if v == "never" else v
    if k == "tuple":
        return f"({', '.join(ty(x, link) for x in v)}{',' if len(v) == 1 else ''})"
    if k == "slice":
        return f"[{ty(v, link)}]"
    if k == "array":
        return f"[{ty(v['type'], link)}; {v['len']}]"
    if k == "impl_trait":
        return f"impl {bounds(v, link)}"
    if k == "dyn_trait":
        out = []
        for t in v["traits"]:
            hrtb = [g["name"] for g in t.get("generic_params", [])]
            out.append((f"for<{', '.join(hrtb)}> " if hrtb else "") + path_text(t["trait"], link))
        return "dyn " + " + ".join(out + ([v["lifetime"]] if v.get("lifetime") else []))
    if k == "borrowed_ref":
        whole = ty(v["type"], link)
        if "dyn_trait" in v["type"] and " + " in whole:
            whole = f"({whole})"
        return "&" + (f"{v['lifetime']} " if v.get("lifetime") else "") + ("mut " if v["is_mutable"] else "") + whole
    if k == "qualified_path":
        self_type = ty(v["self_type"], link)
        trait = v.get("trait")
        if trait and trait.get("path") and self_type != "Self":
            return f"<{self_type} as {path_text(trait, link)}>::{v['name']}"
        return f"{self_type}::{v['name']}"
    if k == "function_pointer":
        sig = v["sig"]
        out = f"fn({', '.join(ty(x, link) for _, x in sig['inputs'])})"
        return out + (f" -> {ty(sig['output'], link)}" if sig.get("output") else "")
    raise ValueError(f"unknown type {k}")


def generics(g, link):
    params = []
    for p in g["params"]:
        k, v = next(iter(p["kind"].items()))
        if k == "type":
            if v["is_synthetic"]:
                continue
            params.append(p["name"] + (f": {bounds(v['bounds'], link)}" if v["bounds"] else "") + (f" = {ty(v['default'], link)}" if v.get("default") else ""))
        elif k == "lifetime":
            if not p["name"].startswith("'life") and p["name"] != "'async_trait":
                params.append(p["name"])
        else:
            params.append(f"const {p['name']}: {ty(v['type'], link)}")
    where = []
    for w in g["where_predicates"]:
        if "bound_predicate" in w:
            b = w["bound_predicate"]
            where.append(f"{ty(b['type'], link)}: {bounds(b['bounds'], link)}")
    return (f"<{', '.join(params)}>" if params else ""), where


def where_text(where):
    return "\nwhere\n" + "".join(f"    {w},\n" for w in where).rstrip("\n") if where else ""


def self_text(name, t, link):
    if name != "self":
        return f"{name}: {ty(t, link)}"
    text = ty(t, lambda n, i: n)
    receiver = re.fullmatch(r"(&?(?:'\w+ )?(?:mut )?)Self", text)
    return f"{receiver[1]}self" if receiver else f"self: {ty(t, link)}"


def function(x, link, public=True):
    f = inner(x)
    g, where = generics(f["generics"], link)
    head = ("pub " if public else "") + ("const " if f["header"]["is_const"] else "") + ("async " if f["header"]["is_async"] else "")
    args = [self_text(n, t, link) for n, t in f["sig"]["inputs"]]
    out = f["sig"].get("output")
    tail = f" -> {ty(out, link)}" if out else ""
    plain = re.sub(r"<[^>]*>", "", html.unescape(", ".join(args)))
    body = f"({', '.join(args)})" if len(x["name"]) + len(plain) < 62 else "(\n" + "".join(f"    {a},\n" for a in args) + ")"
    return f"{head}fn {x['name']}{g}{body}{tail}{where_text(where)}"


# ---- Where every item lives -------------------------------------------------

modules = {}  # "session" -> {"module": item, "items": [...], "again": [...]}
where_is = {}  # item id -> (module, anchor)


def features(x):
    found = []
    for a in x["attrs"]:
        text = a.get("other", "") if isinstance(a, dict) else str(a)
        if "CfgTrace" in text:
            found += re.findall(r'name: "feature", value: Some\("([^"]+)"\)', text)
    return found


def place(i, module, anchor):
    where_is.setdefault(i, (module, anchor))


def collect(x, name):
    page = modules[name] = {"module": x, "items": [], "again": [], "features": features(x)}
    for i in inner(x)["items"]:
        one = item(i)
        if one is None:
            continue
        if kind(one) == "module":
            collect(one, f"{name}::{one['name']}" if name else one["name"])
        elif kind(one) == "use":
            use, target = inner(one), item(inner(one)["id"]) if inner(one)["id"] is not None else None
            held = any("no_inline" in str(a) for a in one["attrs"])
            if target is None or target["crate_id"] != 0 or held or name == "prelude" or kind(target) == "module":
                page["again"].append(one)
            else:
                page["items"].append(target)
        else:
            page["items"].append(one)


def field_anchor(x, field):
    """A field's anchor, which gives way to a method of the same name."""
    taken = any(m["name"] == field["name"] for m in methods(x))
    return f"{x['name']}.{field['name']}" + ("-field" if taken else "")


def anchors(name, page):
    for x in page["items"]:
        if HOME.get(x["name"], name) != name:
            continue
        place(x["id"], name, x["name"])
        k = kind(x)
        body = inner(x)
        if k == "struct":
            fields = body["kind"].get("plain", {}).get("fields", []) if isinstance(body["kind"], dict) else []
            for f in fields:
                place(f, name, field_anchor(x, item(f)))
        if k == "enum":
            for v in body["variants"]:
                place(v, name, f"{x['name']}.{item(v)['name']}")
        if k == "trait":
            for m in body["items"]:
                place(m, name, f"{x['name']}.{item(m)['name']}")
        if k in ("struct", "enum"):
            for m in methods(x):
                place(m["id"], name, f"{x['name']}.{m['name']}")


def methods(x):
    out = []
    for i in inner(x)["impls"]:
        one = item(i)
        if one and inner(one)["trait"] is None and one["span"]:
            out += [item(m) for m in inner(one)["items"] if item(m) and item(m)["visibility"] == "public"]
    return sorted(out, key=lambda m: (filename(m), m["span"]["begin"]))


collect(item(doc["root"]), "")
# Submodules first: an item re-exported by `model` is described in `model::gemini`.
for name, page in sorted(modules.items(), key=lambda m: "::" not in m[0]):
    if name and name != "prelude":
        anchors(name, page)
for name, page in modules.items():  # keep each item on one page, list it on the others
    kept = []
    for x in page["items"]:
        if name and where_is.get(x["id"], (name,))[0] != name:
            page["again"].append(x)
        else:
            kept.append(x)
    page["items"] = kept


def slug(module):
    return module.replace("::", "-")


def address(i, here):
    """The site's address of an item, from the page of module `here`."""
    if i in where_is:
        module, anchor = where_is[i]
        return ("" if module == here else f"{slug(module)}.md") + f"#{anchor}"
    x = item(i)
    if x and x["crate_id"] == 0 and kind(x) == "module":
        for name, page in modules.items():
            if page["module"] is x:
                return f"{slug(name)}.md" if name else "index.md"
    p = paths.get(str(i))
    if p and p["crate_id"] != 0:
        crate = doc["external_crates"][str(p["crate_id"])]
        base = crate["html_root_url"]
        if base and crate["name"] in ("std", "core", "alloc") and p["kind"] in ("struct", "trait", "enum", "module"):
            base = "https://doc.rust-lang.org/stable/"
            file = "/".join(p["path"]) + "/index.html" if p["kind"] == "module" else "/".join(p["path"][:-1]) + f"/{p['kind']}.{p['path'][-1]}.html"
            return base + file
    return None


def linker(here):
    """Type names in a signature, linked as HTML."""

    def link(name, i):
        to = address(i, here) if i is not None else None
        if not to or to.startswith("https"):
            return html.escape(name)
        page, _, anchor = to.partition("#")
        page = page and f"../{page[:-3]}/"
        return f'<a href="{page}#{anchor}">{html.escape(name)}</a>'

    return link


KEYWORDS = r"\b(pub|fn|async|const|struct|enum|trait|type|where|impl|dyn|mut|for|self|Self)\b"


def code(text):
    """A signature: `text` is Rust with links already in it."""
    out = []
    for part in re.split(r"(<a [^>]*>[^<]*</a>)", text):
        if part.startswith("<a "):
            out.append(part)
        else:
            part = html.escape(html.unescape(part), quote=False)
            out.append(re.sub(KEYWORDS, r"<b>\1</b>", part))
    return f'<pre class="api-sig" tabindex="0"><code>{"".join(out)}</code></pre>'


# ---- Documentation comments -------------------------------------------------


def prose(x, here, first=False):
    """A doc comment as the site's Markdown: links resolved, hidden lines gone."""
    text = x["docs"] or ""
    links = {k: address(v, here) for k, v in x["links"].items()}
    out, fence, held = [], None, []

    def flush():
        if held:
            out.append(resolve("\n".join(held), links))
            held.clear()

    for line in text.split("\n"):
        mark = re.match(r"\s*```(.*)", line)
        if mark and fence is None:
            flush()
            tags = set(filter(None, re.split(r"[,\s]+", mark[1])))
            fence = "rust" if not tags or tags <= {"rust", "no_run", "ignore", "should_panic"} else mark[1]
            out.append(line[: line.index("```")] + "```" + fence)
        elif mark:
            out.append(line)
            fence = None
        elif fence is not None:
            if fence == "rust" and re.match(r"\s*#( |$)", line):
                continue
            out.append(re.sub(r"^(\s*)##", r"\1#", line) if fence == "rust" else line)
        else:
            head = re.match(r"#+ (.*)", line)
            held.append(f"**{head[1]}**" if head else line)
    flush()
    text = "\n".join(out).strip()
    text = re.sub(r"```rust\n\n+", "```rust\n", text)
    return text.split("\n\n")[0].replace("\n", " ") if first else text


def resolve(text, links):
    defs = {}

    def define(m):
        defs[m[1]] = m[2]
        return ""

    text = re.sub(r"^\[([^\]]+)\]: (\S+)\s*$", define, text, flags=re.M)

    def to(target):
        if re.match(r"https?:|#", target):
            return target
        base, _, anchor = target.partition("#")
        found = links.get(target) or links.get(base)
        return found

    def inline(m):
        url = to(m[2])
        return f"[{m[1]}]({url})" if url else m[1]

    def short(m):
        label = m[1]
        target = m[3] or label
        if target in defs:
            url = to(defs[target])
        else:
            url = links.get(target) or links.get(target.strip("`"))
            if not url and target not in links and target.strip("`") not in links:
                return m[0]
        return f"[{label}]({url})" if url else label

    text = re.sub(r"\[((?:`[^`]*`|[^\[\]`])+)\]\(([^)\s]+)\)", inline, text)
    # What `inline` wrote is skipped here by the lookahead for "(".
    return re.sub(r"\[((?:`[^`]+`|[A-Za-z_:]+))\](\[([^\]]*)\])?(?!\()", short, text)


def cell(text):
    return text.replace("\n", " ").replace("|", "\\|")


# ---- Pages ------------------------------------------------------------------

KINDS = [("trait", "Traits"), ("struct", "Structs"), ("enum", "Enums"), ("function", "Functions"), ("type_alias", "Type aliases"), ("constant", "Constants")]
RUSTDOC_KIND = {"type_alias": "type", "function": "fn"}
SKIP = {"StructuralPartialEq", "Freeze", "RefUnwindSafe", "UnwindSafe"}


def item_features(x):
    return features(x) or FILE_FEATURES.get(filename(x), [])


def badge(names):
    if not names:
        return ""
    text = " or ".join(f"`{n}`" for n in names)
    return f'<div class="requires" markdown><span>Feature {text}</span></div>\n\n'


def rustdoc_url(module, x):
    # Items of model::gemini and others are documented where they are public.
    k = kind(x)
    return f"{RUSTDOC}adkit/{module.replace('::', '/')}/{RUSTDOC_KIND.get(k, k)}.{x['name']}.html"


def meta(module, x):
    return f"[In rustdoc]({rustdoc_url(module, x)}){{ .api-meta }} [Source]({SOURCE}{filename(x)}){{ .api-meta }}"


def implementations(x, here):
    """The traits a type implements, without blanket and automatic ones."""
    own, others = [], []
    for i in inner(x)["impls"]:
        one = item(i)
        if not one:
            continue
        im = inner(one)
        t = im["trait"]
        if not t or im["is_synthetic"] or im["blanket_impl"] or im["is_negative"]:
            continue
        name = t["path"].split("::")[-1]
        if name in SKIP:
            continue
        text = name + args_text(t.get("args"), lambda n, _: n)
        to = address(t["id"], here)
        if to and not to.startswith("https"):
            own.append(f"[`{text}`]({to})")
        else:
            others.append(f"`{text}`")
    return ", ".join(sorted(set(own)) + sorted(set(others)))


def declaration(x, here):
    link = linker(here)
    k, body = kind(x), inner(x)
    head = "".join("#[non_exhaustive]\n" for a in x["attrs"] if a == "non_exhaustive")
    if k == "struct":
        g, where = generics(body["generics"], link)
        shape = body["kind"]
        if isinstance(shape, dict) and "plain" in shape:
            fields = [item(f) for f in shape["plain"]["fields"]]
            hidden = shape["plain"]["has_stripped_fields"]
            if not fields:
                return f"{head}pub struct {x['name']}{g} {{ /* private fields */ }}{where_text(where)}"
            lines = "".join(f"    pub {f['name']}: {ty(inner(f), link)},\n" for f in fields)
            return f"{head}pub struct {x['name']}{g}{where_text(where)} {{\n{lines}{'    /* private fields */' + chr(10) if hidden else ''}}}"
        if isinstance(shape, dict):
            parts = [ty(inner(item(f)), link) if f is not None else "/* private */" for f in shape["tuple"]]
            parts = [f"pub {p}" if not p.startswith("/*") else p for p in parts]
            return f"{head}pub struct {x['name']}{g}({', '.join(parts)}){where_text(where)};"
        return f"{head}pub struct {x['name']};"
    if k == "enum":
        lines = "".join(f"    {variant(item(v), link)},\n" for v in body["variants"])
        return f"{head}pub enum {x['name']}{generics(body['generics'], link)[0]} {{\n{lines}}}"
    if k == "trait":
        g, where = generics(body["generics"], link)
        sup = bounds(body["bounds"], link)
        return f"{head}pub trait {x['name']}{g}{': ' + sup if sup else ''}{where_text(where)}"
    if k == "type_alias":
        return f"pub type {x['name']}{generics(body['generics'], link)[0]} = {ty(body['type'], link)};"
    if k == "constant":
        return f"pub const {x['name']}: {ty(body['type'], link)} = {html.escape(body['const']['expr'], quote=False)};"
    if k == "function":
        return function(x, link)
    raise ValueError(k)


def variant(v, link):
    k = inner(v)["kind"]
    if k == "plain":
        return v["name"]
    if "tuple" in k:
        return f"{v['name']}({', '.join(ty(inner(item(f)), link) for f in k['tuple'])})"
    return f"{v['name']} {{ {', '.join(item(f)['name'] + ': ' + ty(inner(item(f)), link) for f in k['struct']['fields'])} }}"


def parts_list(title, rows):
    out = [f"**{title}**{{ .api-part }}", ""]
    for name, anchor, text in rows:
        text = text or ""
        out += [f'<span id="{anchor}"></span>`{name}`', ":   " + text.replace("\n", "\n    "), ""]
    return out


def write_item(x, here):
    k, body = kind(x), inner(x)
    out = [f"## `{x['name']}` {{ #{x['name']} }}", ""]
    out += [badge(item_features(x)).strip(), ""] if item_features(x) and not modules[here]["features"] else []
    out += [code(declaration(x, here)), "", prose(x, here), ""]
    if k == "struct" and isinstance(body["kind"], dict) and body["kind"].get("plain", {}).get("fields"):
        fields = [item(f) for f in body["kind"]["plain"]["fields"]]
        plain = lambda n, _: n  # noqa: E731
        out += parts_list("Fields", [(f"{f['name']}: {ty(inner(f), plain)}", field_anchor(x, f), prose(f, here)) for f in fields])
    if k == "enum":
        rows = []
        for v in map(item, body["variants"]):
            text = prose(v, here)
            shape = inner(v)["kind"]
            if isinstance(shape, dict) and "struct" in shape:
                text += "\n\n" + "\n".join(f"- `{item(f)['name']}`: {cell(prose(item(f), here))}" for f in shape["struct"]["fields"])
            rows.append((variant(v, lambda n, _: n), f"{x['name']}.{v['name']}", text))
        out += parts_list("Variants", rows)
    if k == "trait":
        members = [item(m) for m in body["items"]]
        for title, chosen in (("Required methods", [m for m in members if kind(m) == "function" and not inner(m)["has_body"]]), ("Provided methods", [m for m in members if kind(m) == "function" and inner(m)["has_body"]])):
            if chosen:
                out += [f"**{title}**{{ .api-part }}", ""]
                for m in chosen:
                    out += write_method(x, m, here, public=False)
        for m in members:
            if kind(m) != "function":
                raise ValueError(f"unexpected trait item {m['name']}")
        kinds = []
        for i in body["implementations"]:
            one = item(i)
            if one and not inner(one)["blanket_impl"] and "resolved_path" in inner(one)["for"]:
                t = inner(one)["for"]["resolved_path"]
                to = address(t["id"], here)
                kinds.append(f"[`{t['path'].split('::')[-1]}`]({to})" if to else f"`{t['path'].split('::')[-1]}`")
        if kinds:
            out += [f"**Implemented by:** {', '.join(sorted(set(kinds)))}", ""]
    if k in ("struct", "enum"):
        own = methods(x)
        if own:
            out += ["**Methods**{ .api-part }", ""]
            for m in own:
                out += write_method(x, m, here)
        done = implementations(x, here)
        if done:
            out += [f"**Implements:** {done}", ""]
    return out + [meta(here, x), ""]


def write_method(x, m, here, public=True):
    if kind(m) != "function":
        signature = f"pub const {m['name']}: {ty(inner(m)['type'], linker(here))}"
    else:
        signature = function(m, linker(here), public)
    need = features(m)
    return [f"### `{m['name']}` {{ #{x['name']}.{m['name']} }}", "", *([badge(need).strip(), ""] if need else []), code(signature), "", prose(m, here), ""]


def used_modules(name):
    """The other modules whose types this one's public API names."""
    seen = set()

    def walk(o):
        if isinstance(o, dict):
            if isinstance(o.get("id"), int) and "path" in o and o["id"] in where_is:
                seen.add(where_is[o["id"]][0])
            for v in o.values():
                walk(v)
        elif isinstance(o, list):
            for v in o:
                walk(v)

    for x in modules[name]["items"]:
        walk({k: v for k, v in inner(x).items()})
        body = inner(x)
        for key in ("impls", "variants", "items"):
            for i in body.get(key, []) if isinstance(body, dict) else []:
                one = item(i)
                if one and kind(one) == "impl":
                    if inner(one)["blanket_impl"] or inner(one)["is_synthetic"]:
                        continue
                    walk(inner(one)["trait"])
                    if inner(one)["trait"] is None:
                        for m in inner(one)["items"]:
                            walk(inner(item(m))) if item(m) else None
                elif one:
                    walk(one["inner"])
        shape = body.get("kind") if isinstance(body, dict) else None
        if isinstance(shape, dict):
            for f in (shape.get("plain") or {}).get("fields", []):
                walk(inner(item(f)))
    return sorted(seen - {name, ""}, key=list(GUIDES).index)


def module_page(name):
    page = modules[name]
    x = page["module"]
    summary = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", prose(x, name, first=True)).replace("`", "").replace('"', "'")
    out = ["---", f"title: adkit::{name}", f'description: "{summary}"', "---", "", "<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->", "", f"# `adkit::{name}`", ""]
    if page["features"]:
        out += [badge(page["features"]).strip(), ""]
    out += [prose(x, name), ""]
    rows = []
    if GUIDES[name]:
        rows.append("**Guides:** " + ", ".join(f"[{t}](../../{to})" for t, to in GUIDES[name]))
    uses = used_modules(name)
    if uses:
        rows.append("**Uses types from:** " + ", ".join(f"[`{m}`]({slug(m)}.md)" for m in uses))
    users = [m for m in GUIDES if name in uses_of[m]]
    if users:
        rows.append("**Used by:** " + ", ".join(f"[`{m}`]({slug(m)}.md)" for m in users))
    for r in rows:
        out += [r, ""]
    items = sorted(page["items"], key=lambda i: ([k for k, _ in KINDS].index(kind(i)), i["name"]))
    if items:
        for k, title in KINDS:
            chosen = [i for i in items if kind(i) == k]
            if chosen:
                out += [f"| {title} | |", "|---|---|"]
                out += [f"| [`{i['name']}`](#{i['name']}) | {cell(prose(i, name, first=True))} |" for i in chosen]
                out += [""]
    again = []
    for one in page["again"]:
        if kind(one) == "use":
            use = inner(one)
            target, path = use["id"], use["source"].lstrip(":").replace("crate::", "")
            label = use["name"]
        else:
            target, path, label = one["id"], one["name"], one["name"]
        to = address(target, name) if target is not None else None
        text = cell(prose(item(target), name, first=True)) if target is not None and item(target) and to else f"From the `{path.split('::')[0]}` crate."
        again.append((label, f"| {f'[`{label}`]({to})' if to else f'`{label}`'} | {text} |"))
    if again:
        out += ["| Re-exports | |", "|---|---|", *[r for _, r in sorted(again, key=lambda a: a[0].lower())], ""]
    for i in items:
        out += write_item(i, name)
    return "\n".join(out)


def index_page():
    out = ["---", "title: API reference", "description: Every public module, type, trait and function of the adkit crate, with its real signature.", "---", "",
           "<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->", "", "# API reference", "",
           "Every public item of the crate, by module, with all features on. The pages are",
           "made from the compiler's description of the crate and the comments in its",
           "source, and CI fails when they fall behind the code. Items that need a [Cargo",
           "feature](../cargo-features.md) say so.", "",
           f"The same reference in the usual Rust form, with every trait implementation and",
           f"the source, is in [rustdoc]({RUSTDOC}adkit/).", "",
           "| Module | What it holds | Feature |", "|---|---|---|"]
    for m in GUIDES:
        p = modules[m]
        need = p["features"]
        out.append(f"| [`{m}`]({slug(m)}.md) | {cell(retarget(prose(p['module'], m, first=True), m))} | {', '.join(f'`{n}`' for n in need)} |")
    out += ["", "[Architecture](../../get-started/architecture.md) shows how the modules fit together.", "", "## All items", ""]
    rows = []
    for m in GUIDES:
        for x in modules[m]["items"]:
            rows.append((x["name"].lower(), f"| [`{x['name']}`]({slug(m)}.md#{x['name']}) | {dict(type_alias='type', function='function').get(kind(x), kind(x))} | [`{m}`]({slug(m)}.md) |"))
    out += ["| Item | Kind | Module |", "|---|---|---|", *[r for _, r in sorted(rows)], ""]
    return "\n".join(out)


def retarget(text, module):
    """Links written for a module's page, moved to the index."""
    return re.sub(r"\]\(#", f"]({slug(module)}.md#", text)


uses_of = {m: used_modules(m) for m in GUIDES}
unlisted = set(modules) - set(GUIDES) - {""}
if unlisted:
    sys.exit(f"modules without a page: {', '.join(sorted(unlisted))}: add them to GUIDES and to mkdocs.yml")

pages = {"index.md": index_page(), **{f"{slug(m)}.md": module_page(m) for m in GUIDES}}
pages = {n: re.sub(r"\n{3,}", "\n\n", t).rstrip() + "\n" for n, t in pages.items()}
if "--check" in sys.argv:
    stale = [n for n, t in pages.items() if not (OUT / n).exists() or (OUT / n).read_text(encoding="utf-8") != t]
    stale += [p.name for p in OUT.glob("*.md") if p.name not in pages]
    if stale:
        sys.exit(f"out of date: {', '.join(stale)}. Run docs/api_reference.py and commit the pages.")
    print(f"{len(pages)} pages are up to date")
else:
    OUT.mkdir(parents=True, exist_ok=True)
    for n, t in pages.items():
        (OUT / n).write_text(t, encoding="utf-8", newline="\n")
    print(f"wrote {len(pages)} pages, {sum(len(p['items']) for p in modules.values())} items, {len(where_is)} anchors")
