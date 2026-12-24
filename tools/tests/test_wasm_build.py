"""Single-player browser preview packaging."""
from pathlib import Path
import tempfile
import unittest

from tools.wasm.build import package_fonts, package_host

ROOT = Path(__file__).resolve().parents[2]


class WasmBuildTests(unittest.TestCase):
    def test_single_player_rebuild_retires_network_scripts(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            output = root / 'output'
            output.mkdir()
            names = ('network.js', 'lobby.js', 'lan_rtc.js')
            for name in names:
                (root / name).touch()
                (output / name).touch()
            package_host(root, output)
            host = (output / 'host.js').read_text(encoding='utf-8')
            for name in names:
                self.assertFalse((output / name).exists(), name)
                self.assertNotIn(name, host)
            self.assertIn('Single player.', (output / 'index.html').read_text(encoding='utf-8'))
            for name in ('LICENSE-GPL', 'SOURCE.md', 'LEGAL.md'):
                self.assertEqual((output / name).read_bytes(), (ROOT / name).read_bytes())

    def test_package_names_its_build_in_the_footer(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            package_host(root, root / 'output', label='Build v1 · fast · single player')
            page = (root / 'output' / 'index.html').read_text(encoding='utf-8')
            self.assertIn('<span id="build">Build v1 · fast · single player</span>', page)
            self.assertNotIn('Unpackaged page', page)

    def test_host_serves_the_skirmish_map_as_a_separate_file(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            package_host(root, root / 'output')
            name = 'Arctic_Circle_16_Ice_Passages.map'
            self.assertEqual((root / 'output' / 'Maps' / name).read_bytes(),
                             (ROOT / 'data' / 'Maps' / name).read_bytes())

    def test_engine_package_ships_the_ice_terrain_files(self):
        with tempfile.TemporaryDirectory() as directory:
            stage = Path(directory)
            package_host(stage, stage / 'out')
            for name in ('vera_ice.mix', 'vera_ice_tiles.ini'):
                self.assertEqual((stage / 'out/pkg/Terrain' / name).read_bytes(),
                                 (ROOT / 'data' / 'Terrain' / name).read_bytes())

    def test_package_carries_the_files_the_engine_fetches_before_starting(self):
        # src/render/text_engine/web_fonts.rs PRELOADS: the engine embeds neither.
        with tempfile.TemporaryDirectory() as directory:
            fonts = Path(directory) / 'fonts'
            package_fonts(fonts)
            for name in ('NotoSans-VF.ttf', 'Unifont-CJK-15.bin', 'OFL-Unifont.txt'):
                self.assertTrue((fonts / name).is_file(), name)


if __name__ == '__main__':
    unittest.main()
