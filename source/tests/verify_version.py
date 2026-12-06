"""Read the linked EXE resource tree independently and check VERSIONINFO."""
from pathlib import Path
import hashlib
import json
import struct
import sys

project = Path(sys.argv[1])
data = (project / 'dist/mknkDesktopCats.exe').read_bytes()
version = (project / 'VERSION').read_text().strip()
quad = tuple(map(int, version.split('.'))) + (0,)
u16 = lambda at: struct.unpack_from('<H', data, at)[0]
u32 = lambda at: struct.unpack_from('<I', data, at)[0]
pe = u32(0x3C)
optional = pe + 24
assert u16(optional) == 0x20B
resource_rva, resource_size = struct.unpack_from('<II', data, optional + 112 + 2 * 8)
assert resource_rva and resource_size
sections = []
table = optional + u16(pe + 20)
for i in range(u16(pe + 6)):
    offset = table + i * 40
    size, rva, raw_size, raw = struct.unpack_from('<4I', data, offset + 8)
    sections.append((rva, max(size, raw_size), raw))

def locate(rva):
    for start, size, raw in sections:
        if start <= rva < start + size:
            return raw + rva - start
    raise AssertionError('Resource RVA is outside the mapped sections')

def resource(kind, ident, language, code_page):
    base = locate(resource_rva)
    node = 0
    for level, wanted in enumerate((kind, ident, language)):
        assert node + 16 <= resource_size
        at = base + node
        named, count = struct.unpack_from('<HH', data, at + 12)
        assert named == 0 and node + 16 + count * 8 <= resource_size
        entries = dict(struct.iter_unpack('<II', data[at+16:at+16+count*8]))
        assert len(entries) == count and wanted in entries, (kind, ident, language)
        target = entries[wanted]
        assert bool(target & 0x80000000) == (level < 2)
        node = target & 0x7FFFFFFF
    assert node + 16 <= resource_size
    rva, size, page, reserved = struct.unpack_from('<4I', data, base + node)
    assert page == code_page and reserved == 0 and size > 0
    assert resource_rva <= rva and rva + size <= resource_rva + resource_size
    return locate(rva), size

# Compare the shell's icon group and each referenced image with the standalone ICO.
ico = (project / 'art_source/icon/mknkDesktopCats.ico').read_bytes()
group_at, group_size = resource(14, 1, 0, 0)
icons = data[group_at:group_at+group_size]
assert ico[:6] == icons[:6]
reserved, icon_type, count = struct.unpack_from('<3H', icons)
assert (reserved, icon_type) == (0, 1) and len(icons) == 6 + 14 * count
icon_sizes = []
for index in range(count):
    entry, group_entry = 6 + 16 * index, 6 + 14 * index
    assert ico[entry:entry+12] == icons[group_entry:group_entry+12]
    width, height, _, _, planes, bits, length, offset = struct.unpack_from('<4B2H2I', ico, entry)
    assert width == height and planes == 1 and bits == 32
    target_id = struct.unpack_from('<H', icons, group_entry+12)[0]
    at, size = resource(3, target_id, 0, 0)
    assert size == length and data[at:at+size] == ico[offset:offset+length]
    icon_sizes.append(width or 256)
assert sorted(icon_sizes) == [16, 20, 24, 32, 40, 48, 64, 128, 256]

payload_start, payload_size = resource(16, 1, 0x0411, 1200)

def parse(at, limit):
    length, value_length, kind = struct.unpack_from('<HHH', data, at)
    end = at + length
    assert length >= 6 and end <= limit
    cursor = at + 6
    key_start = cursor
    while u16(cursor):
        cursor += 2
        assert cursor + 2 <= end
    key = data[key_start:cursor].decode('utf-16le')
    cursor = (cursor + 2 + 3) & ~3
    value_bytes = value_length * 2 if kind else value_length
    assert cursor + value_bytes <= end
    value = data[cursor:cursor + value_bytes]
    cursor = (cursor + value_bytes + 3) & ~3
    children = {}
    while cursor < end:
        child, child_end = parse(cursor, end)
        assert child['key'] not in children
        children[child['key']] = child
        cursor = (child_end + 3) & ~3
    return {'key': key, 'kind': kind, 'value': value, 'children': children}, end

root, end = parse(payload_start, payload_start + payload_size)
assert end == payload_start + payload_size and root['key'] == 'VS_VERSION_INFO'
fixed = struct.unpack('<13I', root['value'])
assert fixed[:2] == (0xFEEF04BD, 0x10000)
expected = ((quad[0] << 16) | quad[1], (quad[2] << 16) | quad[3])
assert fixed[2:4] == expected and fixed[4:6] == expected
assert fixed[6:11] == (0x3F, 0, 0x40004, 1, 0)
table = root['children']['StringFileInfo']['children']['041104B0']['children']
strings = {key: child['value'].decode('utf-16le').removesuffix('\0') for key, child in table.items()}
assert strings['FileVersion'] == '.'.join(map(str, quad))
assert strings['ProductVersion'] == version
assert strings['CompanyName'] == 'ネコシステム社'
assert strings['ProductName'] == strings['FileDescription'] == 'ゆりちゃん ＆ オニャンコポン'
assert strings['OriginalFilename'] == 'mknkDesktopCats.exe'
translation = root['children']['VarFileInfo']['children']['Translation']['value']
assert struct.unpack('<HH', translation) == (0x0411, 1200)
for text in ('バージョン情報…', 'バージョン: ' + version, 'ゆりちゃん ＆ オニャンコポン  v' + version):
    assert text.encode('utf-16le') in data, 'Missing runtime version UI: ' + text
blob = (project / 'build/assets/sprites.rle').read_bytes()
# The user approved new walking images; reference/rest checks own image provenance.
assert struct.unpack_from('<6I', blob, 4) == (2, 425, 425, 2, 14, 48)
assert blob in data
result = {'result': 'PASS', 'productVersion': version, 'fileVersion': strings['FileVersion'],
          'resourceLanguage': 'Japanese/Unicode', 'resourceRvaValid': True,
          'current76ImageBundleEmbedded': True, 'runtimeVersionLabelsPresent': True,
          'embeddedIconSizesVerified': icon_sizes,
          'windowsExplorerTested': False}
report_path = project / 'build/reference-validation.json'
report = json.loads(report_path.read_text())
report['versionInformation'] = result
report_path.write_text(json.dumps(report, ensure_ascii=False, indent=2))
print(json.dumps(result))
