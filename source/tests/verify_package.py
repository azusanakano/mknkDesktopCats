"""Exercise the release command on a tiny working tree with private decoys."""
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'tools'))
import package_release


class ReleaseTest(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.output = self.root / 'mknkDesktopCats_v1.2.3_Windows_x64.zip'
        self.script = self.root / 'source/tools/package_release.py'
        for name in package_release.release_files():
            self.put(name, name)
        shutil.copyfile(package_release.__file__, self.script)
        self.put('source/VERSION', '1.2.3')
        self.put('source/package.json', '{"version":"1.2.3"}')
        self.put('VERSION.txt', '1.2.3')
        self.put('source/dist/mknkDesktopCats.exe', 'mknkDesktopCats.exe')
        self.put('preview/asset-report.json', '{"version":"1.2.3"}')
        self.put('preview/walk-check.html', '<title>v1.2.3</title>')
        # Mirror the actual build layout, independently of the packaging map.
        for path in (self.root / 'preview').rglob('*'):
            if path.suffix in ('.png', '.json'):
                relative = path.relative_to(self.root / 'preview').as_posix()
                target = self.root / 'source/build/assets' / relative.replace('_frames/', '/')
                target.parent.mkdir(exist_ok=True, parents=True)
                shutil.copyfile(path, target)
        self.put('source/tests/validation-report.json', json.dumps({
            'result': 'PASS', 'version': '1.2.3', 'transformedRgbaMismatches': 0,
            'originalSourceBytesVerified': True, 'versionInformation': {'productVersion': '1.2.3'},
            'exeSha256': hashlib.sha256(b'mknkDesktopCats.exe').hexdigest(),
        }))

    def put(self, name, value):
        path = self.root / name
        path.parent.mkdir(exist_ok=True, parents=True)
        path.write_text(value, encoding='utf-8')

    def package(self):
        return subprocess.run([sys.executable, '-O', self.script, '--output', self.output],
                              capture_output=True, encoding='utf-8', errors='replace')

    def test_repeat_build_and_manifest(self):
        for name in ['.git/config', '.env', 'old.zip', 'source/tools/private.py',
                     'source/build/log.txt', 'preview/notes.txt', 'source/node_modules/a.js']:
            self.put(name, 'private')
        for _ in range(2):
            result = self.package()
            self.assertEqual(result.returncode, 0, result.stderr)
            prefix = self.output.stem + '/'
            with zipfile.ZipFile(self.output) as archive:
                manifest = (self.root / 'SHA256SUMS.txt').read_bytes()
                self.assertEqual(archive.read(prefix + 'SHA256SUMS.txt'), manifest)
                expected = {prefix + 'SHA256SUMS.txt'}
                for line in manifest.decode().splitlines():
                    digest, name = line.split('  ', 1)
                    data = archive.read(prefix + name)
                    self.assertEqual(digest, hashlib.sha256(data).hexdigest())
                    self.assertNotEqual(data, b'private')
                    self.assertNotIn(name, [self.output.name, 'source/dist/mknkDesktopCats.exe'])
                    expected.add(prefix + name)
                self.assertCountEqual(archive.namelist(), expected)
                self.assertIn(prefix + 'mknkDesktopCats.exe', expected)
                self.assertEqual(sum('/walk_frames/' in p for p in expected), 16)
                self.assertEqual(sum('/rest_frames/' in p for p in expected), 12)

    def test_bad_inputs_leave_previous_release_intact(self):
        self.put(self.output.name, 'previous')
        self.put('SHA256SUMS.txt', 'previous')
        for name in ['source/dist/mknkDesktopCats.exe', 'mknkDesktopCats.exe', 'VERSION.txt',
                     'preview/asset-report.json', 'preview/walk-check.html', 'preview/rest_frames/yuri_sleep.png']:
            path = self.root / name
            previous = path.read_bytes()
            if name.endswith('.png'):
                path.unlink()
            elif name.endswith('.json'):
                self.put(name, '{"version":"1.0.0"}')
            else:
                self.put(name, 'stale')
            self.assertNotEqual(self.package().returncode, 0, name)
            self.assertEqual(self.output.read_bytes(), b'previous')
            self.assertEqual((self.root / 'SHA256SUMS.txt').read_bytes(), b'previous')
            path.write_bytes(previous)

    def test_stale_files_leave_previous_release_intact(self):
        self.output.write_bytes(b'previous')
        manifest = self.root / 'SHA256SUMS.txt'
        manifest.write_bytes(b'previous')
        for name, stale in [
                ('preview/walk_frames/yuri_walk_01.png', 'wrong frame'),
                ('preview/rest_frames/onyankopon_sleep.png', 'wrong pose'),
                ('preview/onyankopon_walk8.png', 'old sheet'),
                ('preview/asset-report.json', '{"version":"1.2.3","width":1}'),
                ('preview/reference-import.json', '{}'),
                ('preview/rest-import.json', '{}'),
                ('source/package.json', '{"version":"1.2.2"}')]:
            with self.subTest(name=name):
                path = self.root / name
                previous = path.read_bytes()
                self.put(name, stale)
                result = self.package()
                path.write_bytes(previous)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(name, result.stderr)
                self.assertEqual(self.output.read_bytes(), b'previous')
                self.assertEqual(manifest.read_bytes(), b'previous')

    def test_blocked_manifest_preserves_archive(self):
        self.output.write_bytes(b'old archive')
        (self.root / 'SHA256SUMS.txt').mkdir()
        self.assertNotEqual(self.package().returncode, 0)
        self.assertTrue(self.output.read_bytes() == b'old archive', 'ZIP replaced before manifest')

    def test_blocked_archive_preserves_manifest(self):
        self.output.mkdir()
        manifest = self.root / 'SHA256SUMS.txt'
        for previous in (None, b'old manifest\r\n'):
            if previous is not None:
                manifest.write_bytes(previous)
            self.assertNotEqual(self.package().returncode, 0)
            self.assertEqual(manifest.read_bytes() if manifest.exists() else None, previous)


if __name__ == '__main__':
    unittest.main()
