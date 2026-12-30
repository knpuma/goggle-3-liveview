"""Collect notices from the exact per-platform Cargo dependency trees, offline."""
import os
import shutil
import subprocess
import sys
import tomllib
from pathlib import Path

here = Path(__file__).resolve().parent
license_dir = here / 'licenses'
registry = Path(os.environ.get('CARGO_HOME', Path.home() / '.cargo')) / 'registry/src'
rust_root = Path(subprocess.check_output(['rustc', '--print', 'sysroot'], text=True).strip())
std = rust_root / 'share/doc/rust'
dest = Path(sys.argv[1])
targets = sys.argv[2:]
dest.mkdir(exist_ok=True, parents=True)

for filename in ('LICENSE', 'LICENSE-MIT-legacy.txt', 'LICENSING.md'):
    shutil.copyfile(filename, dest / filename)
shutil.copyfile(std / 'COPYRIGHT-library.html', dest / 'Rust-standard-library.html')
shutil.copyfile(std / 'licenses/Apache-2.0.txt', dest / 'Apache-2.0.txt')
if any('windows' in target for target in targets):
    compiler = Path(shutil.which('x86_64-w64-mingw32-clang'))
    shutil.copyfile(compiler.parent.parent / 'LICENSE.TXT', dest / 'LLVM-LICENSE.txt')

# Some releases only include the license at the upstream workspace root.
# Stored filenames carry the source repository and its exact commit.
def upstream(prefix):
    return next(license_dir.glob(prefix + '-*'))

def documents(crate, name):
    paths = sorted(p for p in crate.iterdir() if p.is_file() and p.name.lower().startswith(
        ('license', 'licence', 'copying', 'copyright', 'notice', 'unlicense')))
    if not paths:
        if name in {'egui', 'egui-winit', 'egui_glow', 'epaint_default_fonts', 'epaint',
                    'eframe', 'ecolor', 'emath'}:
            paths = [upstream('emilk-egui')]
        elif name == 'clipboard-win':
            paths = [upstream('DoumanAsh-clipboard-win')]
        elif name == 'profiling':
            paths = [upstream('aclysma-profiling')]
        elif name == 'dispatch':
            # Steven Sheldon's dispatch 0.2.0 declares MIT in its Cargo manifest.
            paths = [upstream('madsmtm-objc2-4fc083f1c6d6784577e38b0ee8dbd344481e2fd2')]
        elif name.startswith(('objc2', 'objc-sys', 'block2', 'dispatch2')):
            paths = sorted(license_dir.glob('madsmtm-objc2-*'))
        else:
            raise RuntimeError(f'Missing dependency license for {crate.name}')
    if name == 'epaint_default_fonts':
        paths.extend(sorted((crate / 'fonts').glob('*.txt')))
    return paths

versions = set()
for target in targets:
    output = subprocess.check_output(
        ['cargo', 'tree', '--locked', '--offline', '--manifest-path', 'Studio/Cargo.toml',
         '--target', target, '-e', 'normal', '--prefix', 'none', '--format', '{p}'], text=True)
    for line in output.splitlines():
        name, version, *_ = line.split()
        if name != 'fpv-studio':
            versions.add((name, version.removeprefix('v')))

with (dest / 'Rust-dependencies.txt').open('w', encoding='utf-8') as out:
    for name, version in sorted(versions):
        crate = next(registry.glob(f'index.crates.io-*/{name}-{version}'))
        info = tomllib.loads((crate / 'Cargo.toml').read_text())['package']
        print('=' * 70, file=out)
        print(name, version, info.get('license', ''), file=out)
        print(f'https://crates.io/crates/{name}/{version}', file=out)
        print(', '.join(info.get('authors', [])), file=out)
        for doc in documents(crate, name):
            print('\n' + doc.name + '\n', file=out)
            print(doc.read_text(encoding='utf-8'), file=out)
print(f'{len(versions)} dependency notices for {", ".join(targets)}')
