"""One release record drives both the GitHub body and the static archive."""
import datetime
import hashlib
from html import escape
import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parent.parent
REPO = "https://github.com/arcforgelab/presentation-studio"
SITE = "https://studio.ekkya.ru"
PLATFORMS = {"windows":"Windows-x64.exe", "macos":"macOS-Universal.dmg", "linux":"Linux-x86_64.run"}
MIGRATOR = ("Windows-x64.exe", "Windows-x64.zip", "macOS-Universal.zip")
LABELS = {
    "Windows-x64.exe": "Windows · x64",
    "Windows-x64.zip": "Windows · x64 · ZIP с инструкцией",
    "macOS-Universal.zip": "macOS · Intel и Apple silicon · ZIP",
    "macOS-Universal.dmg": "macOS · Intel и Apple silicon",
    "Linux-x86_64.run": "Arch Linux · x86_64",
    "Source.zip": "Исходный код · ZIP",
}


def semver(v):
    if not re.fullmatch(r"(?:0|[1-9]\d{0,5})(?:\.(?:0|[1-9]\d{0,5})){2}", v, re.ASCII):
        raise ValueError("Expected X.Y.Z")
    return tuple(map(int,v.split(".")))


def names(v, product="Studio"):
    semver(v)
    suffixes = PLATFORMS.values() if product == "Studio" else MIGRATOR
    return [f"Ekkya-{product}-{v}-{suffix}" for suffix in suffixes]


def distribution(v):
    return names(v) + names(v,"Migrator") + [f"Ekkya-Studio-{v}-Source.zip"]


def identity(file):
    return "Migrator" if file.startswith("Ekkya-Migrator-") else "Studio"


def link(v, file):
    path = "migrator" if identity(file) == "Migrator" else "api/v1/updates/download"
    return f"/{path}/{v}/{file}"


def size(n):
    return f"{n / 1048576:.1f} МиБ".replace(".", ",")


def info(path):
    if path.is_symlink() or not path.is_file() or path.stat().st_size < 1_000_000:
        raise ValueError(f"Missing or truncated file {path.name}")
    with path.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    return dict(file=path.name, sha256=digest, bytes=path.stat().st_size)


def notes(v):
    semver(v)
    path = ROOT / "docs" / "releases" / (v+".md")
    lines = [s.strip() for s in path.read_text(encoding="utf8").splitlines() if s.strip()]
    if len(lines)<2 or not lines[0].startswith("# ") or any(not s.startswith("- ") for s in lines[1:]):
        raise ValueError(f"{path} must contain a heading and a bullet list")
    return dict(title=lines[0][2:],changes=[s[2:] for s in lines[1:]])


def validate(record):
    v = record["version"]
    semver(v)
    datetime.date.fromisoformat(record["date"])
    if not isinstance(record["title"],str) or not record["title"].strip() or not isinstance(record["changes"], list) or not record["changes"]:
        raise ValueError("Missing release description")
    if any(not isinstance(line,str) or not line.strip() for line in record["changes"]):
        raise ValueError("Invalid change")
    expected = set(distribution(v))
    files = record["files"]
    found = {f["file"] for f in files}
    if len(files) != len(found) or not found or not found <= expected:
        raise ValueError("Unexpected or duplicated file")
    for product in ("Studio","Migrator"):
        group = set(names(v,product))
        if any(identity(f)==product for f in found) and not group <= found:
            raise ValueError(f"Incomplete {product} set")
    for item in files:
        if type(item["bytes"]) is not int or item["bytes"] < 1_000_000 or not re.fullmatch("[a-f0-9]{64}",item["sha256"]):
            raise ValueError("Invalid size or SHA-256")
    return record


def history(path=None):
    result = json.loads((path or ROOT/"packaging/history.json").read_text(encoding="utf8"))
    if len({r["version"] for r in result}) != len(result):
        raise ValueError("There can only be one record per version")
    return [validate(r) for r in result]


def sums(files):
    return "".join(f'{f["sha256"]}  {f["file"]}\n' for f in files)


def github_body(record):
    validate(record)
    body = ["## "+record["title"], "", *("- "+s for s in record["changes"]), "",
            "Предварительные сборки. У Windows нет подписи издателя, у macOS нет нотариального заверения Apple.",
            "", "| Файл | Размер | SHA-256 |", "|---|---:|---|"]
    for item in record["files"]:
        name = item["file"]
        url = f'{REPO}/releases/download/v{record["version"]}/{name}'
        body.append(f'| [{name}]({url}) | {size(item["bytes"])} | `{item["sha256"]}` |')
    return "\n".join(body)+"\n"


def shell(title, path, content):
    return f'''<!doctype html>
<html lang="ru"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{escape(title)} · Ekkya Studio</title>
<link rel="canonical" href="{SITE}{path}"><link rel="icon" href="/assets/logo.svg">
<link rel="stylesheet" href="/assets/studio.css"><link rel="stylesheet" href="/assets/releases.css">
<script defer src="/assets/releases.js"></script></head>
<body class="archive">
<div class="mast"><header class="top wrap">
<a href="/" class="brand"><img src="/assets/logo.svg" width="36" height="36" alt="">Ekkya <span>Studio</span></a>
<nav aria-label="Разделы сайта"><a href="/features/">Возможности</a><a href="/releases/">Версии</a><a class="parent" href="https://ekkya.ru/">Ekkya ↗</a></nav>
<a href="/#download" class="signin">Скачать</a></header></div>
<main class="wrap">{content}</main>
<footer><div class="wrap"><a href="/">Ekkya Studio</a><a href="https://ekkya.ru/">Ekkya ↗</a>
<a href="{REPO}/releases">GitHub Releases ↗</a></div></footer></body></html>
'''


def render(root, records, current, migrator):
    root.mkdir(parents=True)
    releases = sorted((validate(r) for r in records), key=lambda r: semver(r["version"]), reverse=True)
    if len({r["version"] for r in releases})!=len(releases):
        raise ValueError("Duplicate release")
    overview = ['<h1>История версий</h1><p class="sub">Изменения, файлы и контрольные суммы Ekkya Studio и Migrator.</p>']
    for r in releases:
        v, files = r["version"],r["files"]
        products = list(dict.fromkeys(identity(f["file"]) for f in files))
        product = " и ".join(products)
        label = f"Ekkya {product} {v}"
        date = datetime.date.fromisoformat(r["date"]).strftime("%d.%m.%Y")
        status = '<span class="latest">Актуальная</span>' if v in (current,migrator) else ""
        path = f"/releases/{v}/"
        title = escape(r["title"])
        summary = escape(r["changes"][0])
        overview.append(f'''<a class="row" href="{path}"><div><time>{date}</time>{status}</div>
<div><h2>{label}</h2><h3>{title}</h3><p>{summary}</p><b>Файлы ({len(files)}) и SHA-256 →</b></div></a>''')
        body = [f'<a class="back" href="/releases/">← История версий</a><h1>{label}</h1><time>{date}</time>{status}',
                f'<h2>{title}</h2><ul>'+''.join(f'<li>{escape(s)}</li>' for s in r["changes"])+'</ul>']
        if not status:
            body.append('<p class="old">Это архивная версия. <a href="/#download">Перейти к актуальным загрузкам →</a></p>')
        body.append('<div class="files"><h2>Файлы</h2><a href="SHA256SUMS.txt" download>Скачать SHA256SUMS.txt ↓</a></div>')
        for f in files:
            name = f["file"]
            suffix = name.split("-",3)[3]
            body.append(f'''<article><div class="file"><h3>{identity(name)} · {LABELS[suffix]}</h3><span>{size(f["bytes"])}</span></div>
<a href="{link(v,name)}" download>{name} ↓</a>
<div class="hash"><span>SHA-256</span><code>{f["sha256"]}</code>
<button type="button" aria-label="Скопировать SHA-256 для {name}" hidden>Копировать</button></div></article>''')
        body.append('<p class="notice">Предварительные сборки. У Windows нет подписи издателя. Для macOS нет нотариального заверения Apple. Проверьте запуск до начала мероприятия.</p>')
        if r.get("github") is True:
            body.append(f'<a href="{REPO}/releases/tag/v{v}">Открыть выпуск на GitHub ↗</a>')
        folder = root/v
        folder.mkdir()
        (folder/"index.html").write_text(shell(label+" · "+r["title"],path,"\n".join(body)))
        (folder/"SHA256SUMS.txt").write_text(sums(files))
        (folder/"release.json").write_text(json.dumps(r,indent=2,ensure_ascii=False)+"\n")
    (root/"index.html").write_text(shell("История версий","/releases/","\n".join(overview)))
