# Build the KongStroke unified installer

Requires NSIS (tested with 3.13), not a Windows SDK. The installer embeds an offline x64 DLL and the settings script from `tsf/installer/trial`. `tsf/assets/brand-v2/KongStroke.ico` is the artwork used by the installer, uninstaller, settings window and the registered TIP profile. `tsf/assets/mode-glyphs/Chinese.ico`, `English.ico` and `Pen.ico` are the native mode-button graphics; the button repaints when the mode changes. `ProfilePen.ico` and `ProfileLight.ico` in `tsf/installer/trial` are the optional separate brand artwork the user can select in Settings.

If the brand changes, regenerate `KongStroke-res.obj`: run `python3 installer/wizard/make-profile-resource.py assets/brand-v2/KongStroke.ico brand.s`, then `clang --target=x86_64-w64-windows-gnu -c brand.s -o assets/brand-v2/KongStroke-res.obj`. Cargo links this resource into the DLL only. The smoke test requires `RT_GROUP_ICON` resource ID 1. To rebuild the mode icons, use `make-brand-icons.py --mode-glyphs <SourceHanSansHC-Regular.otf> <new-staging-folder>` and compare both glyphs before replacing their assets.

## Rust payload

```sh
export RUSTFLAGS='-C linker=rust-lld -C link-self-contained=yes'
cargo build --manifest-path tsf/Cargo.toml --release --features trial --lib --bin trial-setup --bin tsf-smoke --bin KongStrokeSettings
```

The payload directory for the installer must contain `hk_stroke_tsf.dll`, `trial-setup.exe`, `KongStrokeSettings.exe`, `Settings.ps1`, `Settings.cmd`, `SourceHanSansHC-Regular.otf` and `OFL-SourceHanSans.txt`. Stage the current `tsf/installer/trial/Settings.ps1`, not a copy from a previous release.

Before packaging, run `tsf-smoke.exe <local DLL> --trial-search`; it must print a PASS line for the absolute-path load, the COM factory and the Windows thread manager. Run `trial-setup.exe status` from the staging directory: it must start and exit 1 with `Run only from the protected trial installation directory`. Unit tests and a successful compiler exit alone do not prove the packaged DLL or worker can load.

## Unified installer

With `makensis` on PATH:

```sh
makensis -WX -V3 \
  "-DPAYLOAD=<payload directory>" \
  "-DWORKERS=tsf/installer/trial" \
  "-DDEST=<output .exe>" \
  tsf/installer/wizard/HKStroke.nsi

```

The x86 NSIS bootstrapper launches native x64 PowerShell through `Sysnative`; the installer and Rust DLL support x64 Windows only. The temporary payload directory inherits Program Files permissions. Setup and uninstall require elevation from the same interactive user; the worker rejects a different account. Setup does not choose a default input method and preserves the existing keyboard list.

`HKStroke.nsi` includes both workers. It reads the 64-bit uninstall version and COM path to select the appropriate flow, and rechecks the selection before writing. Workers still enforce the original install and upgrade preconditions; a rejected update never falls back to a fresh install. Keep `RELEASE` in step with `Install.ps1`. For a supported graphical installation starting at 10.5.9, the update worker stages a new version-named DLL in the same protected directory, updates its COM server path, TSF profile icon path, display version and allowlisted files, and transactionally migrates the current user's owned Settings link and installs a one-shot Startup link. It does not remove the input method, write or reset the user's preferences, or schedule deletion on reboot. Keep the old DLL for processes that still hold it. The shortcut is synced after a Settings save or at the next sign-in; no worker runs continuously.

Shortcut migration requires the original install account's owned `港筆設定.lnk`, including the legacy `Settings.cmd` target. If that shortcut was deleted or renamed, the updater stops before changing the installation; it does not search for or replace other shortcuts.

## Release tests

The Windows Rust fixture `prefix_pick_learns_for_the_next_composition_but_not_for_an_unknown_scope` uses a private TSF store and isolated registry key to check that a short stroke sequence counts only upon a successful selection, ranks within the prefix group on the next composition, and does neither when the field cannot be verified. Exact-code candidates keep priority and wildcard sequences do not consume learned counts.

Also run the private TSF fixtures for the same context losing verified scope during paging or at the write lock, and for a draft terminated before the choice is committed. A typing fallback may still insert a dictionary-ordered choice, but it must not count it. If the pending list used personal ordering, losing eligibility inside the write session must veto the choice rather than insert a different character at the same index. A no-op write round trip is not a confirmed insertion.

`test-update-check.ps1` checks numeric version ordering, stable release metadata and official link construction. `test-update-check-ui.ps1 -Font <SourceHanSansHC-Regular.otf>` runs native Settings controls under Windows PowerShell (`-STA`); the offline fixture never launches a browser or writes preferences. Add `-Live` to explicitly exercise the real GitHub API from the button; it still does not launch the browser. Running either fixture without `-Live` makes no network request.

Run `test-install-rollback-ownership.ps1` against the packaged install worker source. Its temporary fixture checks that maintenance contention prevents the first mutation, a failed directory creation does not erase another operation's preferences or uninstall record, and pending reboot cleanup stops setup even if the directory no longer exists. The install, update and uninstall workers must use the same maintenance lock.

Produce one public `KongStroke-Setup-v<version>-Win11-x64.exe`; `Update.nsi` is retained only as the legacy separate builder. Run `python3 test-unified-package.py <installer> --seven-zip <path-to-7z> --payload <payload directory>` from this directory to extract and compare the embedded workers and shared payload. Build `test-unified-route.nsi` with `-DDEST=<fixture exe>` and `-DEXPECT_HOST_WORKER=Update.ps1` on a machine with KongStroke installed, or `Install.ps1` on a clean machine, then run the fixture and require exit 0. The fixture only reads the registry and does not run either lifecycle worker.

`verify-wizard.ps1` drives the graphical installer with Windows UI Automation and must run in a clean Windows Sandbox as `WDAGUtilityAccount`, with the package mapped read-only and a separate evidence directory writable. Pass `-Installer`, `-Evidence` and `-TypingFixture` (the fixture is `../trial/TrialTypingFixture.ps1`). When staging the verifier for PowerShell 5.1, copy it as UTF-8 with BOM because it locates Traditional Chinese button labels. Do not run the verifier on the host. The gate verifies cancellation without state changes, visible install and uninstall buttons, registry and shortcut readback, real typing and settings launch, preserved input defaults and original keyboards, and queued deletion if the DLL is in use. Compare the published executable's SHA-256 against `InstallerHash` in the passing `wizard-result.json`.

`test-inplace-update.ps1` exercises the updater on Windows against private fixture registry keys and shortcuts with two production DLLs (`-OldDll`, `-NewDll`), the new helper (`-Launcher`), a locked old DLL and unique temp files. Use `-FromVersioned -PreviousRelease 10.5.21` for the current upgrade gate. Before shipping, run `tsf-smoke.exe <extracted hk_stroke_tsf.dll> --trial-search` on Windows for the final installer payload: an artifact without the `trial` Cargo feature can export both COM functions and still reject the installed CLSID (0x80040111). A payload hash check alone does not test COM compatibility. It tests launch migration, preservation of privacy and input preferences, rollback after a registry write fails, successful coexistence, idempotency, refusal to downgrade and rejection of an unrelated DLL path. `test-launch-registration.ps1` and `test-settings-sync.ps1` cover portable fixture paths without real user settings or Startup changes.

`pwsh -File tsf/installer/wizard/test-update-partial-replace.ps1` models Win32 error 1177 for both an installed script and the Settings link by moving the original into the backup before throwing. It checks original bytes and absence, continued rollback of unrelated entries, and preservation of recovery evidence when the target or backup cannot be trusted. It works in a unique temp directory with no real registry, shell, or input-setting changes.

`verify-lifecycle.ps1` installs in a Sandbox account, opens the installed `港筆設定.lnk` and requires a new Settings window, checks preference saving, and verifies uninstall cleanup.

Separately verify the actual Windows 11 taskbar search on a test system: focus its search box, select 港筆 from the taskbar input menu, type `IKUI`, confirm Windows renders a candidate list with `中`, select it, verify `中` appears in the query, and verify Escape cancels without leaving stroke glyphs. Retest Notepad and uninstallation. Private TSF-store tests do not cover automatic shell activation or DLL trust. If policy blocks an unsigned build, leave policy unchanged and use a trusted signed test build.
