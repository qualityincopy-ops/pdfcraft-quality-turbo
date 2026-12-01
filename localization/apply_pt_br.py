"""Merge local PT-BR overrides into the pinned upstream catalogs, keeping all other locales."""
from pathlib import Path
import sys
import re

root = Path(sys.argv[1]) / 'locales' / 'pt-br'
entries = {}
for line in Path(__file__).with_name('pt-br.tsv').read_text(encoding='utf-8').splitlines():
    key, value = line.split('\t')
    assert key not in entries
    assert sorted(re.findall(r'\{[^}]*\}', key)) == sorted(re.findall(r'\{[^}]*\}', value))
    assert key.endswith('…') == value.endswith('…')
    entries[key] = value

def merge(path, add_plain):
    lines = path.read_text(encoding='utf-8-sig').splitlines()
    existing = set()
    out = []
    for line in lines:
        cols = line.split('\t')
        if not line.startswith('#') and len(cols) == 3:
            context, source, target = cols
            existing.add((context, source))
            # Leave ID, plural and other special rows intact.
            if context == "" and source in entries:
                line = '\t'.join((context, source, entries[source]))
        out.append(line)
    if add_plain:
        out.extend('\t' + key + '\t' + value for key, value in entries.items() if ('', key) not in existing)
    path.write_text('\n'.join(out) + '\n', encoding='utf-8')

for name in ('common.tsv', 'pdfcraft.tsv'):
    merge(root / name, True)
print(f'PT-BR: {len(entries)} local entries merged into common and PdfCraft catalogs')
