# Build the KongStroke graphical installer and updater

Requires NSIS (tested with 3.13), not a Windows SDK. The installer embeds an offline x64 DLL and the settings script from `tsf/installer/trial`. `tsf/assets/brand-v2/KongStroke.ico` is the artwork used by the installer, uninstaller, settings window and the registered TIP profile. `tsf/assets/mode-glyphs/Chinese.ico`, `English.ico` and `Pen.ico` are the native mode-button graphics; the button repaints when the mode changes. `ProfilePen.ico` and `ProfileLight.ico` in `tsf/installer/trial` are the optional separate brand artwork the user can select in Settings.

If the brand changes, regenerate `KongStroke-res.obj`: run `python3 installer/wizard/make-profile-resource.py assets/brand-v2/KongStroke.ico brand.s`, then `clang --target=x86_64-w64-windows-gnu -c brand.s -o assets/brand-v2/KongStroke-res.obj`. Cargo links this resource into the DLL only. The smoke test requires `RT_GROUP_ICON` resource ID 1. To rebuild the mode icons, use `make-brand-icons.py --mode-glyphs <SourceHanSansHC-Regular.otf> <new-staging-folder>` and compare both glyphs before replacing their assets.

## Rust payload

```sh
export RUSTFLAGS='-C linker=rust-lld -C link-self-contained=yes'
cargo build --manifest-path tsf/Cargo.toml --release --features trial --lib --bin trial-setup --bin tsf-smoke
```

The payload directory for the installer must contain `hk_stroke_tsf.dll`, `trial-setup.exe`, `Settings.ps1`, `Settings.cmd`, `SourceHanSansHC-Regular.otf` and `OFL-SourceHanSans.txt`. The updater needs only `hk_stroke_tsf.dll`.

Before packaging, run `tsf-smoke.exe <local DLL> --trial-search`; it must print a PASS line for the absolute-path load, the COM factory and the Windows thread manager. Run `trial-setup.exe status` from the staging directory: it must start and exit 1 with `Run only from the protected trial installation directory`. Unit tests and a successful compiler exit alone do not prove the packaged DLL or worker can load.

## Installer and updater

With `makensis` on PATH:

```sh
makensis -WX -V3 \
  "-DPAYLOAD=<payload directory>" \
  "-DWORKERS=tsf/installer/trial" \
  "-DDEST=<output .exe>" \
  tsf/installer/wizard/HKStroke.nsi

makensis -WX -V3 \
  "-DPAYLOAD=<payload directory>" \
  "-DWORKERS=tsf/installer/trial" \
  "-DDEST=<output .exe>" \
  tsf/installer/wizard/Update.nsi
```

The x86 NSIS bootstrapper launches native x64 PowerShell through `Sysnative`; the installer and Rust DLL support x64 Windows only. The temporary payload directory inherits Program Files permissions. Setup and uninstall require elevation from the same interactive user; the worker rejects a different account. Setup does not choose a default input method and preserves the existing keyboard list.

`Update.nsi` targets installed graphical builds starting at 10.5.9 and keeps `RELEASE` in step with `Install.ps1`. It stages a new version-named DLL in the same protected directory and updates only its COM server path, TSF profile icon path, display version and the allowlisted program files. It does not remove the input method, touch the user's preferences or schedule deletion on reboot. Keep the old DLL for processes that still hold it.

## Release tests

`verify-wizard.ps1` drives the graphical installer with Windows UI Automation and must run in a clean Windows Sandbox as `WDAGUtilityAccount`, with the package mapped read-only and a separate evidence directory writable. Pass `-Installer`, `-Evidence` and `-TypingFixture` (the fixture is `../trial/TrialTypingFixture.ps1`). When staging the verifier for PowerShell 5.1, copy it as UTF-8 with BOM because it locates Traditional Chinese button labels. Do not run the verifier on the host. The gate verifies cancellation without state changes, visible install and uninstall buttons, registry and shortcut readback, real typing and settings launch, preserved input defaults and original keyboards, and queued deletion if the DLL is in use. Compare the published executable's SHA-256 against `InstallerHash` in the passing `wizard-result.json`.

`test-inplace-update.ps1` exercises the updater against private fixture registry keys with two production DLLs, a locked old DLL and unique temp files. It tests rollback after a registry write fails, successful coexistence, idempotency, refusal to downgrade and rejection of an unrelated DLL path.

`verify-lifecycle.ps1` installs, exercises the settings window and uninstalls in a Sandbox account, and asserts that the settings tree is removed even when learned-character counts exist.

Separately verify the actual Windows 11 taskbar search on a test system: focus its search box, select 港筆 from the taskbar input menu, type `IKUI`, confirm Windows renders a candidate list with `中`, select it, verify `中` appears in the query, and verify Escape cancels without leaving stroke glyphs. Retest Notepad and uninstallation. Private TSF-store tests do not cover automatic shell activation or DLL trust. If policy blocks an unsigned build, leave policy unchanged and use a trusted signed test build.
