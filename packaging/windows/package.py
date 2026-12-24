"""Assemble the Windows x64 folder from named inputs only. Never package a played directory."""

import argparse
from hashlib import sha256
from io import BytesIO
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from urllib.request import urlopen
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[2]
HERE = Path(__file__).resolve().parent
HARNESS = ROOT / "integrations/harness"
GAME = "RA2 AI Online.exe"
PYTHON_VERSION = "3.14.11"
# https://www.python.org/downloads/release/python-31411/ (Windows embeddable package, 64-bit)
PYTHON_ZIP = f"python-{PYTHON_VERSION}-embed-amd64.zip"
URL = f"https://www.python.org/ftp/python/{PYTHON_VERSION}/{PYTHON_ZIP}"
SHA256 = "52b9775fe08eb7344068fb2ea161482cd78fdccbbe921603271cd60aaaec5964"
FILES = (
    "launcher.py", "game_data.py", "server.py", "lounge.py", "atlas.py", "knowledge.py",
    "briefing.py", "views.py", "configure_mcp.py", "model_limit.json", "knowledge/objects.toml",
    "knowledge/custom.example.toml",
)
NOTICES = (
    "SOURCE.md", "LICENSE-GPL", "LEGAL.md", "LICENSES/Ares.txt", "LICENSES/KratosPP.txt",
    "docs/en/phobos.md", "docs/en/kratos.md", "src/render/fonts/README.md",
    "src/render/fonts/OFL.txt", "src/render/fonts/OFL-CJK.txt", "src/render/fonts/OFL-Unifont.txt",
)


def copy(source: Path, dest: Path):
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, dest)


def embed_python(dest: Path, archive: Path | None):
    if archive:
        data = archive.read_bytes()
    else:
        with urlopen(URL, timeout=90) as response:
            data = response.read(32 * 1024 * 1024)
    if sha256(data).hexdigest() != SHA256:
        raise ValueError(f"Incorrect SHA-256 for {PYTHON_ZIP}. Use the unmodified archive from python.org.")
    with ZipFile(BytesIO(data)) as package:
        package.extractall(dest)
    # Keep embedded Python isolated from PATH, site packages, the working directory
    # and PYTHONPATH. Its ._pth paths are resolved relative to the runtime DLL.
    (dest / "python314._pth").write_bytes(b"python314.zip\r\n.\r\n..\\harness\r\n")
    for name in ("vcruntime140.dll", "vcruntime140_1.dll"):
        copy(dest / name, dest.parent.parent / name)


def stage(folder: Path, exe: Path, archive: Path | None):
    copy(exe, folder / GAME)
    embed_python(folder / "runtime/python", archive)
    scripts = folder / "runtime/harness"
    for item in FILES:
        copy(HARNESS / item, scripts / item)
    # The glossary uses only object names. Keep it independent of a source checkout.
    language = (ROOT / "src/i18n/vera20k.zh-CN.ini").read_text(encoding="utf-8-sig")
    names = [s for s in language.splitlines() if s.casefold().startswith("name:")]
    if not names:
        raise ValueError("Chinese object names are missing")
    (scripts / "knowledge/names.ini").write_text("\n".join(names) + "\n", encoding="utf-8")
    for item in NOTICES:
        copy(ROOT / item, folder / item)
    copy(ROOT / "Install.ps1", folder / "Install.ps1")
    # Share the agent instructions, without shipping source-only links.
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    setup = readme.split("<!-- mcp-setup -->", 1)[1].split("<!-- /mcp-setup -->", 1)[0].strip()
    (folder / "README.md").write_text(
        "# RA2 AI Online · 1.0\n\n[玩家指南](使用说明.md) · "
        "[游戏工具参考](runtime/harness/MCP.zh-CN.md)\n\n" + setup + "\n", encoding="utf-8")
    copy(HERE / "PLAYER.zh-CN.md", folder / "使用说明.md")
    copy(HARNESS / "MCP.zh-CN.md", scripts / "MCP.zh-CN.md")
    copy(HARNESS / "KNOWLEDGE.zh-CN.md", scripts / "KNOWLEDGE.zh-CN.md")
    (folder / "GameData").mkdir()
    (folder / "GameData/说明.txt").write_text(
        "可以留空。首次打开游戏后选择自己安装的《尤里的复仇》目录即可。\n"
        "此目录只供自己使用。请勿将原版游戏资源打包发布。\n", encoding="utf-8-sig")


def check_runtime(folder: Path):
    # Only run during explicit packaging, before the output folder appears.
    # Missing DLLs or Python modules fail the build without opening a game.
    win = Path(os.environ["SystemRoot"])
    env = {k: v for k, v in os.environ.items()
           if not k.upper().startswith(("VERA20K_", "PYTHON", "RA2_"))}
    env["PATH"] = os.pathsep.join([str(win / "System32"), str(win)])
    env["LOCALAPPDATA"] = str(folder.parent / "validation")
    checks = (
        "import ctypes, sqlite3, struct, sys, tomllib, launcher, server, knowledge\n"
        "assert sys.version.split()[0] == " + repr(PYTHON_VERSION) + "\n"
        "assert struct.calcsize('P') == 8 and launcher.PACKAGED and launcher.GAME.is_file()\n"
        "assert knowledge.names() and knowledge.Knowledge().cards\n"
        "assert not knowledge.CUSTOM.exists()\n"
        "assert launcher.lounge.MAX_MODELS >= 1\n"
    )
    for command in ([folder / "runtime/python/python.exe", "-B", "-X", "utf8", "-c", checks],
                    [folder / GAME, "--version"]):
        subprocess.run(command, cwd=folder.parent, env=env, stdin=subprocess.DEVNULL,
                       check=True, timeout=60)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--python-zip", type=Path, help=f"Use a local copy of {PYTHON_ZIP}")
    parser.add_argument("--out", type=Path, default=ROOT / "dist/RA2-AI-Online-1.0-windows-x64")
    args = parser.parse_args()
    if os.name != "nt":
        parser.error("Packaging requires Windows x64.")
    out = args.out.resolve()
    if out.exists():
        parser.error(f"Refusing to overwrite an existing directory. Choose a new --out path: {out}")
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent) as temp:
        folder = Path(temp) / "RA2AI"
        stage(folder, args.exe.resolve(strict=True), args.python_zip)
        check_runtime(folder)
        folder.rename(out)
    print(out / GAME)


if __name__ == "__main__":
    main()
