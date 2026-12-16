"""Verify the exact NSIS package carries both workers and one shared payload."""
from argparse import ArgumentParser
from pathlib import Path
from subprocess import run, DEVNULL
from tempfile import TemporaryDirectory


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('installer', type=Path)
    parser.add_argument('--seven-zip', type=Path, required=True)
    parser.add_argument('--payload', type=Path, required=True)
    args = parser.parse_args()
    wizard = Path(__file__).resolve().parent
    trial = wizard.parent / 'trial'
    required = {
        name: trial / name for name in (
            'Install.ps1', 'Update.ps1', 'UpdateCore.ps1', 'Uninstall.ps1',
            'TrialCommon.ps1', 'Settings.ps1', 'ProfileIcon.ps1',
            'ProfilePen.ico', 'ProfileLight.ico',
        )
    }
    required.update({name: args.payload / name for name in (
        'hk_stroke_tsf.dll', 'trial-setup.exe', 'KongStrokeSettings.exe',
        'Settings.cmd', 'SourceHanSansHC-Regular.otf', 'OFL-SourceHanSans.txt',
    )})
    required['README.md'] = wizard / 'README-Wizard.md'
    required['KongStroke.ico'] = wizard.parent.parent / 'assets' / 'brand-v2' / 'KongStroke.ico'
    with TemporaryDirectory(prefix='kongstroke-package-') as directory:
        run([str(args.seven_zip), 'x', '-y', f'-o{directory}', str(args.installer.resolve())],
            check=True, stdout=DEVNULL)
        paths = list(Path(directory).rglob('*'))
        for name, source in required.items():
            copies = [path for path in paths if path.name == name and path.is_file()]
            if len(copies) != 1:
                raise SystemExit(f'Expected one embedded {name}, found {len(copies)}')
            if copies[0].read_bytes() != source.read_bytes():
                raise SystemExit(f'Embedded {name} does not match the verified input')
        if any(p.suffix.lower() == '.exe' and p.name.lower().startswith('kongstroke-update') for p in paths):
            raise SystemExit('Unexpected separate nested updater')
    print(f'PASS: both workers and shared payload verified ({len(required)} package entries)')


if __name__ == '__main__':
    main()
