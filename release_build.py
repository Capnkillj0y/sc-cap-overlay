"""Build the Windows installer, update EXE, and their SHA-256 checksums."""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from ship_art import PACK
from updater import ASSET, sha256_file, valid_repo, version_tuple

SETUP_ASSET = 'RWR-X-Setup.exe'


def build_installer(version):
    compiler = shutil.which('ISCC.exe') or shutil.which('iscc')
    if not compiler:
        for base in (os.environ.get('ProgramFiles(x86)'), os.environ.get('ProgramFiles')):
            if base:
                candidate = Path(base)/'Inno Setup 6'/'ISCC.exe'
                if candidate.is_file():
                    compiler = str(candidate)
                    break
    if not compiler:
        raise RuntimeError('Install Inno Setup 6 from https://jrsoftware.org/isinfo.php, or use the GitHub workflow.')
    subprocess.run([compiler, '/DAppVersion='+version, str(Path('installer/setup.iss').resolve())], check=True)
    setup = Path('dist')/SETUP_ASSET
    if not setup.is_file():
        raise RuntimeError('Installer build did not produce '+SETUP_ASSET)
    Path(str(setup)+'.sha256').write_text(sha256_file(setup)+'  '+SETUP_ASSET+'\n', encoding='ascii')


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--repository',default='')
    parser.add_argument('--metadata-only',action='store_true')
    args=parser.parse_args()
    root=Path(__file__).resolve().parent
    os.chdir(root)
    version=re.search(r'^__version__ = "([^"]+)"',Path('sc_capacitor_ocr.py').read_text(encoding='utf-8'),re.M).group(1)
    version_tuple(version)
    packs = sorted(Path(PACK).glob('*.zip'))
    if not packs:
        raise FileNotFoundError('Missing ship artwork archives')
    if not Path('assets/orbit-planet.png').is_file():
        raise FileNotFoundError('Missing Overview planet')
    if args.repository:
        if not valid_repo(args.repository): raise ValueError('Use owner/repository.')
        Path('update_config.json').write_text(json.dumps({'repository':args.repository,'check_on_startup':True},indent=2),encoding='utf-8')
    if not args.metadata_only:
        if os.name!='nt': raise RuntimeError('Build this Windows release on Windows or use the included GitHub workflow.')
        cmd=[sys.executable,'-m','PyInstaller','--noconfirm','--clean','--onefile','--windowed',
             '--runtime-hook','orbit_sta.py',
             '--name','SC_Capacitor_Overlay','--icon','sc_capacitor.ico','--hidden-import','win32cred','--hidden-import','win32crypt','--hidden-import','glass_skin','--hidden-import','updater','--collect-submodules','grpc','--hidden-import','google.protobuf.internal.api_implementation','--hidden-import','google._upb._message','--collect-all','pygame','--collect-all','customtkinter']
        from importlib.util import find_spec
        lib = Path(find_spec("webview").origin).parent / "lib"
        cmd += ["--collect-all", "pythonnet", "--collect-all", "clr_loader",
                "--add-binary", str(lib / "Microsoft.Web.WebView2.Core.dll") + ";orbit_runtime",
                "--add-binary", str(lib / "runtimes/win-x64/native/WebView2Loader.dll") + ";orbit_runtime"]
        notes = Path('releases') / f'v{version}.md'
        if not notes.read_text(encoding='utf-8').strip():
            raise ValueError(f'Empty release notes: {notes}')
        cmd += ['--add-data', f'{notes.as_posix()};releases']
        for name in ('orbit.html','sc_capacitor.ico','sc_capacitor_icon.png','glass_cockpit_skin.png','update_config.json'):
            cmd+=['--add-data',name+';.']
        for pack in packs:
            cmd += ['--add-data', f'{pack.as_posix()};{PACK}']
        cmd += ['--add-data', 'assets/orbit-planet.png;assets']
        cmd += ['--add-data', 'assets/Orbitron.ttf;assets', '--add-data', 'assets/Orbitron-OFL.txt;assets']
        cmd += ['--add-data', 'assets/Radar-Chirp.wav;assets',
                '--add-data', 'assets/Altitude.wav;assets', '--add-data', 'assets/PullUp.wav;assets']
        from voice_alerts import voice_assets
        for _, asset in voice_assets():
            cmd += ['--add-data', f'{asset.as_posix()};{asset.parent.as_posix()}']
        subprocess.run(cmd+['sc_capacitor_ocr.py'],check=True)
        exe=Path('dist')/ASSET
        if not exe.is_file(): raise RuntimeError('Build did not produce the release executable.')
        if os.environ.get('GITHUB_ACTIONS') == 'true':
            subprocess.run([str(exe.resolve()), '--test-key-storage'],check=True,timeout=60)
            import tempfile
            with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as temp:
                env = dict(os.environ, SC_CAPACITOR_DATA_DIR=temp)
                result = subprocess.run([str(exe.resolve()), '--test-orbit'], env=env, timeout=70)
                if result.returncode:
                    log = Path(temp)/'app_log.txt'
                    if log.exists():
                        print(log.read_text(encoding='utf-8',errors='replace')[-3000:])
                    result.check_returncode()
        Path(str(exe)+'.sha256').write_text(sha256_file(exe)+'  '+ASSET+'\n',encoding='ascii')
        build_installer(version)
    Path('release-info.json').write_text(json.dumps({'version':version,'tag':'v'+version}),encoding='utf-8')
    print('Release version: v'+version)


if __name__=='__main__': main()
