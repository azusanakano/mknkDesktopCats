#!/usr/bin/env python3
"""Package a validated build from a checkout or an extracted release."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import tempfile
import zipfile


def preview_assets():
    """Map each copied preview file to its original under build/assets."""
    assets = {f'preview/{name}': name for name in
              ('asset-report.json', 'reference-import.json', 'rest-import.json')}
    for cat in ('yuri', 'onyankopon'):
        assets[f'preview/{cat}_walk8.png'] = f'{cat}_walk8.png'
        for slot in range(1, 9):
            name = f'{cat}_walk_{slot:02d}.png'
            assets['preview/walk_frames/' + name] = 'walk/' + name
        for action in ('sit', 'sleep', 'stretch', 'paw', 'jump', 'alert'):
            name = f'{cat}_{action}.png'
            assets['preview/rest_frames/' + name] = 'rest/' + name
    return assets


def release_files():
    """Only ship named inputs, even when the output is inside the checkout."""
    yield from ('BUILD-REPORT.txt', 'CHANGELOG.md', 'README.md', 'VERSION.txt',
                'mknkDesktopCats.exe', 'はじめに.txt')
    for name in ('mknkKotaroChako.exe', 'README.md', 'SHA256SUMS.txt', 'はじめに.txt'):
        yield 'mknkKotaroChako_1.0.0/' + name
    yield from ('preview/walk-check.html', 'preview/walk-preview.mp4')
    yield from preview_assets()
    for cat in ('yuri', 'onyankopon'):
        for template in ('reference/{}_walk_sheet.jpg', 'rest/{}_green.png',
                         'run/{}_run_sheet.png', 'typing/{}.png', 'walk/{}_cycle.png'):
            yield 'source/art_source/' + template.format(cat)
    groups = {
        '': 'AGENTS.md README.md VERSION build.sh package.json',
        'art_source/': ('icon/mknkDesktopCats.ico icon/mknkDesktopCats.png rest/README.md '
                        'overlays/onyankopon_walk_fur.png walk/onyankopon_f07.png'),
        'src/': ('app_version.h gesture_animation.h main.c motion.h pet_behavior.h reference_walk.h '
                 'render.h run_animation.h settings.h simulation.h sprites.h version_ui.h walk_animation.h win32_min.h'),
        'src/rust/': 'lib.rs behavior.rs gait.rs motion.rs gesture.rs heart.rs sprites.rs',
        'tests/': ('animation_test.c app_icon_test.c behavior_test.c core_compat.c gesture_test.c layout_test.c '
                   'reference_test.c render_test.c settings_test.c version_ui_test.c run_tests.sh '
                   'approved-walk-v1.8.2.json base-v1.9.2.json preserved-v1.9.0.json validation-report.json '
                   'verify_app_icon.mjs verify_assets.mjs verify_package.py verify_pe.py '
                   'verify_preserved.mjs verify_reference.mjs verify_rest.mjs verify_version.py'),
        'tools/': ('build_app_icon.mjs build_assets.mjs build_gesture_preview.mjs build_preview_video.py '
                   'build_reference_viewer.mjs build_version.py import_reference.mjs import_rest.mjs '
                   'build_core.sh make_import_libs.mjs package_release.py render_gesture_preview.rs run_animation.mjs '
                   'walk_viewer_template.html'),
    }
    for folder, names in groups.items():
        for name in names.split():
            yield 'source/' + folder + name


def sha(data):
    return hashlib.sha256(data).hexdigest()


def publish(archive, output, manifest, data):
    """Stage each replacement on its destination volume, with a rollback copy."""
    if manifest.is_symlink() or (manifest.exists() and not manifest.is_file()):
        raise ValueError('Expected a regular SHA256SUMS.txt')
    with tempfile.TemporaryDirectory(dir=manifest.parent) as scratch:
        replacement = Path(scratch) / 'new'
        backup = Path(scratch) / 'previous'
        replacement.write_bytes(data)
        if manifest.exists():
            shutil.copy2(manifest, backup)
        replacement.replace(manifest)
        try:
            archive.replace(output)
        except OSError:
            if backup.exists():
                backup.replace(manifest)
            else:
                manifest.unlink()
            raise


def check_preview(name, data, built):
    expected = built.read_bytes()
    if name.endswith('.json'):
        # Git checkouts may use CRLF while Node writes LF.
        expected = expected.replace(b'\r\n', b'\n')
        data = data.replace(b'\r\n', b'\n')
    if data != expected:
        raise ValueError(f'Stale preview, copy the current build output to {name}')


def package(root, output):
    version = (root / 'source/VERSION').read_text(encoding='utf-8').strip()
    prefix = f'mknkDesktopCats_v{version}_Windows_x64'
    if not re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+', version) or output.name != prefix + '.zip':
        raise ValueError('Invalid version or ZIP filename')
    files = sorted(release_files())
    copies = preview_assets()
    for name in files:
        path = root / name
        if path.resolve(strict=True) != path or not path.is_file():
            raise ValueError(f'Expected a regular release file: {name}')

    report = json.loads((root / 'source/tests/validation-report.json').read_text(encoding='utf-8'))
    if (report['result'] != 'PASS' or report['version'] != version or
            report['transformedRgbaMismatches'] != 0 or report['originalSourceBytesVerified'] is not True or
            report['versionInformation']['productVersion'] != version or
            (root / 'VERSION.txt').read_text(encoding='utf-8').strip() != version):
        raise ValueError('Validation report or version mismatch')
    if sha((root / 'source/dist/mknkDesktopCats.exe').read_bytes()) != report['exeSha256']:
        raise ValueError('Unvalidated dist executable')
    preview = json.loads((root / 'preview/asset-report.json').read_text(encoding='utf-8'))
    if (preview['version'] != version or
            f'v{version}<' not in (root / 'preview/walk-check.html').read_text(encoding='utf-8')):
        raise ValueError('Rebuild the preview for this version')

    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as scratch:
        temporary = Path(scratch) / output.name
        digests = {}
        with zipfile.ZipFile(temporary, 'w', zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
            for name in files:
                data = (root / name).read_bytes()
                if name in copies:
                    check_preview(name, data, root / 'source/build/assets' / copies[name])
                if name == 'source/package.json' and json.loads(data)['version'] != version:
                    raise ValueError('Version mismatch in source/package.json')
                digests[name] = sha(data)
                archive.writestr(f'{prefix}/{name}', data)
            if digests['mknkDesktopCats.exe'] != report['exeSha256']:
                raise ValueError('Release executable differs from the validated build')
            manifest = ''.join(f'{digest}  {name}\n' for name, digest in digests.items()).encode()
            archive.writestr(f'{prefix}/SHA256SUMS.txt', manifest)
        digests['SHA256SUMS.txt'] = sha(manifest)
        with zipfile.ZipFile(temporary) as archive:
            if archive.namelist() != [f'{prefix}/{name}' for name in digests]:
                raise ValueError('Unexpected archive contents')
            for name, digest in digests.items():
                if sha(archive.read(f'{prefix}/{name}')) != digest:
                    raise ValueError(f'Archive checksum mismatch: {name}')
        publish(temporary, output, root / 'SHA256SUMS.txt', manifest)
    print(json.dumps({'archive': str(output.resolve()), 'file_count': len(digests),
                      'bytes': output.stat().st_size, 'sha256': sha(output.read_bytes()),
                      'integrity': 'PASS'}))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    package(Path(__file__).resolve().parents[2], parser.parse_args().output)
