; PS2-REFORGE per-user installer (EPIC-017 TASK-324, ADR-0011, D-15).
; Built only by tools/release/build_installer.py on the GitHub runner.
; It has never been compiled or run by the author of this file: treat the
; syntax as unverified until the first runner build and the manual test.
;
; Per user, no administrator rights, nothing outside {app}, a Start menu
; entry and the per-user uninstall entry. The data directory of the program
; is never created, changed or removed by install or uninstall. No code
; section, no network, no toolchain, no engine. The installer is not signed.

#ifndef AppVersion
  #error Give the version with /DAppVersion=X.Y.Z
#endif
#ifndef PayloadDir
  #error Give the checked payload directory with /DPayloadDir=...
#endif
#ifndef OutputDir
  #error Give the output directory with /DOutputDir=...
#endif

[Setup]
AppId={{3AF4C536-AEEC-4132-9540-818975A2C133}
AppName=PS2-REFORGE
AppVersion={#AppVersion}
AppVerName=PS2-REFORGE {#AppVersion}
AppPublisher=PS2-REFORGE contributors
AppPublisherURL=https://github.com/AlexGalhardo/PS2-REFORGE
DefaultDirName={localappdata}\Programs\ps2-reforge
DefaultGroupName=PS2-REFORGE
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=ps2-reforge-{#AppVersion}-windows-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
InfoBeforeFile=INFO-BEFORE.txt
UninstallDisplayName=PS2-REFORGE {#AppVersion}
UninstallDisplayIcon={app}\reforge-app.exe
VersionInfoVersion={#AppVersion}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Files]
Source: "{#PayloadDir}\reforge.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\reforge-app.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\README-PORTABLE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\LICENSE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\LICENSE-MIT"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\LICENSE-APACHE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\LICENSE-GPL-3.0"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\THIRD_PARTY_LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\SBOM.cdx.json"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\MANIFEST.json"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\PS2-REFORGE"; Filename: "{app}\reforge-app.exe"
