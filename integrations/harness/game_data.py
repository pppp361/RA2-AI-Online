"""Windows first-run data selection for the portable build. Only the human opens a dialog."""

import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
PACKAGED = Path(__file__).resolve().parent.parent.name == "runtime"
BASE = Path(os.environ.get("LOCALAPPDATA", Path.home())) / "RA2AI" if PACKAGED else ROOT / "target" / "harness"
WORK = BASE / "1.0"
GAME = (ROOT / "RA2 AI Online.exe" if PACKAGED else
        BASE / "bin" / "1.0" / ("vera20k.exe" if os.name == "nt" else "vera20k"))


def current(work: Path) -> Path:
    """Use the exact selection the host checked, also for an already waiting MCP."""
    try:
        path = Path((work / "game-folder.txt").read_text(encoding="utf-8").strip())
        if path.is_absolute() and path.is_dir():
            return path
    except (OSError, ValueError):
        pass
    raise FileNotFoundError("请先打开 RA2 AI Online，选择可用的《尤里的复仇》游戏目录。")


def candidates(root: Path, work: Path):
    yield root / "GameData"
    if override := os.environ.get("RA2_DIR"):
        yield Path(override)
    try:
        yield current(work)
    except FileNotFoundError:
        pass
    for key in ("ProgramFiles(x86)", "ProgramFiles"):
        if base := os.environ.get(key):
            yield Path(base) / "Steam/steamapps/common/Command & Conquer Red Alert II"
            yield Path(base) / "EA Games/Command and Conquer Red Alert II"
            yield Path(base) / "Origin Games/Command and Conquer Red Alert II"


def choose_folder(message: str) -> Path:
    # The official embeddable Python distribution omits Tk. Use the Windows shell.
    import ctypes as c
    from ctypes import wintypes as w

    class BrowseInfo(c.Structure):
        _fields_ = [("owner", w.HWND), ("root", c.c_void_p), ("display", w.LPWSTR),
                    ("title", w.LPCWSTR), ("flags", w.UINT), ("callback", c.c_void_p),
                    ("param", w.LPARAM), ("image", c.c_int)]

    ole = c.WinDLL("ole32")
    shell = c.WinDLL("shell32")
    shell.SHBrowseForFolderW.argtypes = [c.POINTER(BrowseInfo)]
    shell.SHBrowseForFolderW.restype = c.c_void_p
    shell.SHGetPathFromIDListW.argtypes = [c.c_void_p, w.LPWSTR]
    shell.SHGetPathFromIDListW.restype = w.BOOL
    ole.CoTaskMemFree.argtypes = [c.c_void_p]
    ole.CoTaskMemFree.restype = None
    if ole.OleInitialize(None) < 0:
        raise RuntimeError("无法打开文件夹选择窗口。请将游戏资源放入 GameData 目录后再启动。")
    try:
        display = c.create_unicode_buffer(260)
        info = BrowseInfo(None, None, c.cast(display, w.LPWSTR), message, 0x51, None, 0, 0)
        item = shell.SHBrowseForFolderW(c.byref(info))
        if not item:
            raise RuntimeError("已取消选择。重新打开游戏可再次选择《尤里的复仇》安装目录。")
        try:
            result = c.create_unicode_buffer(260)
            if not shell.SHGetPathFromIDListW(item, result):
                raise RuntimeError("无法读取目录，请选择本机文件夹。")
            return Path(result.value)
        finally:
            ole.CoTaskMemFree(item)
    finally:
        ole.OleUninitialize()


def check(exe: Path, folder: Path, work: Path) -> str:
    """Delegate file formats and optional content to the game's production reader."""
    with tempfile.TemporaryDirectory(dir=work) as tmp:
        report = Path(tmp) / "required.txt"
        try:
            result = subprocess.run(
                [exe, "--check-game-data", folder, tmp], cwd=work,
                stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0), timeout=120,
            )
        except subprocess.TimeoutExpired as error:
            raise RuntimeError("检查游戏资源超时，请检查安装目录是否能正常读取。") from error
        if not report.is_file():
            raise RuntimeError("游戏未生成资源检查报告，请检查是否完整解压程序。")
        required = report.read_text(encoding="utf-8").strip()
        if required:
            return required.splitlines()[0][:100]
        if result.returncode:
            raise RuntimeError(f"游戏资源检查异常退出，代码 {result.returncode}。")
        return ""


def setup(root: Path, work: Path, exe: Path):
    """Run under human.lock. Publish only the validated path to waiting seats."""
    work.mkdir(parents=True, exist_ok=True)
    prompt = "请选择自己的《尤里的复仇》安装目录（含 ra2md.mix）"
    seen = set()
    for folder in candidates(root, work):
        if folder in seen or not (folder / "ra2md.mix").is_file():
            continue
        seen.add(folder)
        error = check(exe, folder, work)
        if not error:
            break
        prompt = f"游戏资源不完整，请重新选择目录。\n{error}"
    else:
        while True:
            folder = choose_folder(prompt)
            error = check(exe, folder, work)
            if not error:
                break
            prompt = f"游戏资源不完整，请重新选择目录。\n{error}"
    temp = work / "game-folder.tmp"
    temp.write_text(str(folder.resolve()), encoding="utf-8")
    temp.replace(work / "game-folder.txt")
