; Instalador de Rust Explorer (Inno Setup 6 o posterior).
;
; - Se instala solo para el usuario actual, sin pedir permisos de administrador
;   (en %LOCALAPPDATA%\Programs\Rust Explorer).
; - Al desinstalar ejecuta "rust-explorer.exe --unregister", que quita la
;   integración con Windows si se había activado (Win+E, abrir carpetas, menú).
; - Tus ajustes y skins (%APPDATA%\Rust Explorer) no se borran.
;
; Compilar:  iscc /DAppVersion=0.1.0 installer\rust-explorer.iss
; (lo hace el flujo .github/workflows/release.yml; espera el .exe en target\release).

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={{6B0E7A52-3F1D-4C6E-9C1B-52525845A001}
AppName=Rust Explorer
AppVersion={#AppVersion}
AppVerName=Rust Explorer {#AppVersion}
AppPublisher=AppsBy-S
AppPublisherURL=https://github.com/AppsBy-S/Rust-Explorer
AppSupportURL=https://github.com/AppsBy-S/Rust-Explorer/issues
DefaultDirName={autopf}\Rust Explorer
DefaultGroupName=Rust Explorer
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
OutputDir=..\dist
OutputBaseFilename=RustExplorer-{#AppVersion}-instalador
SetupIconFile=..\assets\app.ico
UninstallDisplayIcon={app}\rust-explorer.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
LicenseFile=..\LICENSE-MIT
CloseApplications=yes

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\rust-explorer.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\skins\*"; DestDir: "{app}\skins"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\SKINS.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE-MIT"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE-APACHE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Rust Explorer"; Filename: "{app}\rust-explorer.exe"
; Por si OpenGL deja la ventana en blanco en algún equipo: dibuja con DirectX (wgpu).
Name: "{group}\Rust Explorer (modo compatible)"; Filename: "{app}\rust-explorer.exe"; Parameters: "--compatible"
Name: "{autodesktop}\Rust Explorer"; Filename: "{app}\rust-explorer.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\rust-explorer.exe"; Description: "{cm:LaunchProgram,Rust Explorer}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; Quita la integración con Windows (solo claves de este usuario que creó la app).
Filename: "{app}\rust-explorer.exe"; Parameters: "--unregister"; Flags: runhidden waituntilterminated; RunOnceId: "QuitarIntegracion"
