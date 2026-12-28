"""Build the static WASM workspace alongside the manual for GitHub Pages."""
from pathlib import Path
import json
import os
import runpy
import shutil
import subprocess
import tomllib

root = Path(__file__).resolve().parents[1]
os.chdir(root)
target = 'wasm32-unknown-unknown'
out = root / 'docs/book/app'
tool = os.environ.get('WASM_BINDGEN', 'wasm-bindgen')
manifest = tomllib.loads(Path('web/Cargo.toml').read_text())
if manifest['package']['version'] != tomllib.loads(Path('Cargo.toml').read_text())['package']['version']:
    raise SystemExit('Update the web and desktop versions together.')
version = manifest['dependencies']['wasm-bindgen'].removeprefix('=')
if not shutil.which(tool) or subprocess.check_output([tool, '--version'], text=True).strip() != f'wasm-bindgen {version}':
    raise SystemExit(f'Install wasm-bindgen-cli {version} for this build.')
subprocess.run(['cargo', 'build', '--locked', '-p', 'cydervis-web', '--target', target, '--release'], check=True)
out.mkdir(parents=True, exist_ok=True)
build = Path(os.environ.get('CARGO_TARGET_DIR', 'target')) / target / 'release'
subprocess.run([tool, '--target', 'web', '--no-typescript', '--out-dir', out, build/'cydervis_web.wasm'], check=True)
# Only deploy the standalone entry point. The private app is packaged in
# the native binary and has separate origin and session checks.
for name in ('hosted.js', 'gs-usb.js', 'controls.js', 'paint.js', 'app.css'):
    shutil.copyfile(root/'web'/name, out/name)
shutil.copyfile(root/'web/hosted.html', out/'index.html')
shutil.copyfile(root/'assets/icon_flat.png', out/'icon.png')
for name in ('imu.dbc', 'vehicle.dbc', 'vehicle.cydervis'):
    shutil.copyfile(root/'examples'/name, out/name)
inventory = runpy.run_path('scripts/desktop-licences.py')
licences = json.loads(inventory['generate']('cydervis-web', [target]))
with (out/'licences.txt').open('w', encoding='utf-8') as f:
    for path in [Path('NOTICE'), Path('LICENSE-MIT'), Path('LICENSE-APACHE'),
                 *sorted(Path('licenses/third-party/egui-default-fonts').glob('*.txt'))]:
        print(path.name, path.read_text(), sep='\n', file=f)
    for dependency in licences['packages']:
        print(dependency['name'], dependency['license'], file=f)
        for name, idx in dependency['files']:
            print(name, licences['texts'][idx], sep='\n', file=f)
if (out/'cydervis_web_bg.wasm').stat().st_size > 8 * 1024**2:
    raise SystemExit('Check the web download size before publishing.')
print(f'Built {out}')
