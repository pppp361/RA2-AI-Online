#!/usr/bin/env python3
"""Build the opt-in browser client and package its host page and game resources."""
import argparse
import html
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib

HOST = Path(__file__).resolve().parent
ROOT = HOST.parents[1]
sys.path.insert(0, str(ROOT))
from tools.cargo_run import build_store, owned_target

# The standard library ships without Wasm atomics, and rebuilding it needs nightly.
THREADS_TOOLCHAIN = 'nightly-2026-10-15'
# wasm-bindgen needs shared, imported memory and these thread-local symbols. A
# retail install needs the full 4 GiB of address space.
THREADS_RUSTFLAGS = ' '.join((
    '-C target-feature=+atomics,+bulk-memory',
    *(f'-C link-arg={arg}' for arg in (
        '--shared-memory', '--import-memory', '--max-memory=4294967296',
        '--export=__wasm_init_tls', '--export=__tls_size', '--export=__tls_align', '--export=__tls_base',
    )),
))


def build_label(profile, threads=False):
    """Name this package in the page footer and diagnostics: source revision, profile and mode."""
    try:
        revision = subprocess.check_output(['git', 'describe', '--tags', '--always', '--dirty'],
                                           cwd=ROOT, text=True, stderr=subprocess.DEVNULL).strip()
    except (OSError, subprocess.CalledProcessError):
        revision = 'unknown revision'
    return f'Build {revision} · {profile} · single player' + (' · threads' if threads else '')


def package_host(stage, destination, label=None):
    """Package the single-player browser preview and its license notices."""
    host = (HOST / 'host.js').read_text(encoding='utf-8')
    page = (HOST / 'index.html').read_text(encoding='utf-8')
    if label:
        page = page.replace('<span id="build">Unpackaged page</span>', f'<span id="build">{html.escape(label)}</span>')
    (stage / 'host.js').write_text(host, encoding='utf-8')
    (stage / 'index.html').write_text(page, encoding='utf-8')
    destination.mkdir(exist_ok=True)
    maps = destination / 'Maps'
    maps.mkdir(exist_ok=True)
    shutil.copy(ROOT / 'data' / 'Maps' / 'Arctic_Circle_16_Ice_Passages.map', maps)
    terrain = destination / 'pkg/Terrain'
    terrain.mkdir(parents=True, exist_ok=True)
    for name in ('vera_ice.mix', 'vera_ice_tiles.ini'):
        shutil.copyfile(ROOT / 'data' / 'Terrain' / name, terrain / name)
    for name in ('index.html', 'host.js'):
        shutil.copyfile(stage / name, destination / name)
    for name in ('LICENSE-GPL', 'SOURCE.md', 'LEGAL.md'):
        shutil.copyfile(ROOT / name, destination / name)
    # A prior build in this directory may have installed additional scripts.
    for name in ('network.js', 'lobby.js', 'lan_rtc.js'):
        (destination / name).unlink(missing_ok=True)


def package_fonts(destination):
    """Copy the bundled fonts, glyph tables and their licences to `pkg/fonts/`. The browser engine
    embeds none: it fetches Noto Sans and the CJK glyph table before the game starts, and each
    other font the first time text needs one (src/render/text_engine/web_fonts.rs)."""
    shutil.rmtree(destination, ignore_errors=True)
    destination.mkdir()
    for source in sorted((ROOT / 'src/render/fonts').iterdir()):
        if source.suffix in ('.ttf', '.otf', '.bin') or (source.name.startswith('OFL') and source.suffix == '.txt'):
            shutil.copyfile(source, destination / source.name)


def snapshot_layout(target):
    """The saved-game layout id the browser build compiles in instead of tracing the saved types
    at run time (src/sim/snapshot.rs), from this source built for the host."""
    subprocess.run([sys.executable, '-m', 'tools.cargo_run', '--', 'build', '-p', 'vera20k-core',
                    '--bin', 'snapshot-layout', '--profile', 'fast', '--locked'], cwd=ROOT, check=True)
    tool = target / 'fast' / ('snapshot-layout.exe' if os.name == 'nt' else 'snapshot-layout')
    return subprocess.check_output([str(tool)], text=True).strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    # `wasm` is the size-optimized package players download; `fast` rebuilds quickly after an edit.
    parser.add_argument('--profile', choices=['wasm', 'fast', 'release'], default='wasm')
    parser.add_argument('--threads', action='store_true', help=f'Run simulation work on a Web Worker pool (builds with {THREADS_TOOLCHAIN})')
    args = parser.parse_args()
    lock = tomllib.loads((ROOT / 'Cargo.lock').read_text())
    version, = {p['version'] for p in lock['package'] if p['name'] == 'wasm-bindgen'}
    cli = shutil.which('wasm-bindgen')
    if not cli or subprocess.check_output([cli, '--version'], text=True).strip() != f'wasm-bindgen {version}':
        parser.error(f'Install the matching binding CLI: cargo install wasm-bindgen-cli --version {version} --locked')
    features = 'wasm,wasm-threads' if args.threads else 'wasm'
    threads = ['-Z', 'build-std=std,panic_abort'] if args.threads else []
    target = owned_target(ROOT, build_store(ROOT)[1])
    env = {**os.environ, 'VERA20K_SNAPSHOT_LAYOUT': snapshot_layout(target)}
    if args.threads:
        env |= {'RUSTUP_TOOLCHAIN': THREADS_TOOLCHAIN, 'RUSTFLAGS': THREADS_RUSTFLAGS}
    subprocess.run([
        sys.executable, '-m', 'tools.cargo_run', '--', 'rustc', '-p', 'vera20k', '--lib', *threads,
        '--target', 'wasm32-unknown-unknown', '--no-default-features', '--features', features,
        '--profile', args.profile, '--locked', '--crate-type', 'cdylib',
        '--', '-C', 'link-arg=-zstack-size=8388608',
    ], cwd=ROOT, env=env, check=True)
    binary = target / 'wasm32-unknown-unknown' / args.profile / 'vera20k.wasm'
    (ROOT / 'target').mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='wasm-package-', dir=ROOT / 'target') as temporary:
        stage = Path(temporary)
        subprocess.run([cli, '--target', 'web', '--out-dir', str(stage / 'pkg'), str(binary)], check=True)
        destination = ROOT / 'target/wasm-dist'
        # Only the package resources and generated bindings go in the distribution.
        package_host(stage, destination, label=build_label(args.profile, args.threads))
        shutil.copytree(stage / 'pkg', destination / 'pkg', dirs_exist_ok=True)
        package_fonts(destination / 'pkg' / 'fonts')
    serve = 'python3 tools/wasm/serve.py' if args.threads else 'python3 -m http.server 8000 --bind 127.0.0.1 --directory target/wasm-dist'
    print(f'Browser build: {destination}\nServe with: {serve}')


if __name__ == '__main__':
    main()
