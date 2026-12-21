; TrueStart-Setup.exe (ADR 0005). The program installs and removes itself; this only wraps its commands.
; Build, from the repository root: cargo build --release, then ISCC.exe installer\truestart.iss

#define Exe "..\target\release\truestart.exe"
; Comes from Cargo.toml through the version info of the exe.
#define Version GetStringFileInfo(Exe, "ProductVersion")
#define Url "https://github.com/MrShevch/TrueStart"
; Where `--install` puts the program.
#define Dir "{commonpf64}\TrueStart"

[Setup]
AppId=TrueStart
AppName=TrueStart
AppVersion={#Version}
AppPublisher=MrShevch
AppPublisherURL={#Url}
AppSupportURL={#Url}/issues
AppUpdatesURL={#Url}/releases
VersionInfoVersion={#Version}
MinVersion=10.0.26100
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
; The folder is fixed, so not even /DIR= may change it.
CreateAppDir=no
UninstallFilesDir={#Dir}
UninstallDisplayIcon={#Dir}\truestart.exe
UninstallDisplaySize={#2 * FileSize(Exe)}
DisableReadyPage=yes
UsePreviousTasks=no
UsePreviousLanguage=no
ShowLanguageDialog=no
WizardStyle=modern dynamic
SetupIconFile=..\assets\truestart.ico
OutputDir=..\target\installer
OutputBaseFilename=TrueStart-Setup

[Languages]
; The first one is for every Windows that is not Russian.
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"

[Messages]
en.WinVersionTooLowError=TrueStart needs Windows 11 version 24H2 or later.
ru.WinVersionTooLowError=Для TrueStart нужна Windows 11 версии 24H2 или новее.
en.OnlyOnTheseArchitectures=TrueStart needs a PC with a 64-bit Intel or AMD processor.
ru.OnlyOnTheseArchitectures=Для TrueStart нужен компьютер с 64-разрядным процессором Intel или AMD.
en.FinishedLabelNoIcons=TrueStart is installed for all users of this PC.%n%nPress the Win key to open it.
ru.FinishedLabelNoIcons=TrueStart установлен для всех пользователей этого компьютера.%n%nНажмите клавишу Win, чтобы открыть его.

[CustomMessages]
en.Option=Optional:
ru.Option=Дополнительно:
en.BlockStart=Turn off the Windows Start menu so that it uses no memory. This affects all users of this PC, and the Win key then works only while TrueStart runs. To undo it, choose Power > Restore the Windows Start menu in TrueStart, or uninstall TrueStart.
ru.BlockStart=Отключить стандартный Пуск, чтобы он не занимал память. Это действует для всех пользователей компьютера, и клавиша Win тогда работает, только пока запущен TrueStart. Вернуть его: «Выключение» > «Вернуть стандартный Пуск» в TrueStart или удаление TrueStart.
en.Installing=Installing and starting TrueStart. This can take up to a minute.
ru.Installing=Установка и запуск TrueStart. Это может занять до минуты.
en.Blocking=Turning off the Windows Start menu...
ru.Blocking=Отключение стандартного Пуска...
en.InstallFailed=TrueStart was not installed completely. Run this setup again to repeat the installation.
ru.InstallFailed=Установка TrueStart не завершена. Чтобы повторить её, запустите эту программу установки ещё раз.
en.BlockFailed=TrueStart is installed, but the Windows Start menu could not be turned off.%n%nPress the Win key to open TrueStart.
ru.BlockFailed=TrueStart установлен, но отключить стандартный Пуск не удалось.%n%nНажмите клавишу Win, чтобы открыть TrueStart.
en.ProgramMissing=The files of TrueStart are damaged, and the Windows Start menu may still be turned off. Run TrueStart-Setup.exe again, then uninstall TrueStart.
ru.ProgramMissing=Файлы TrueStart повреждены, а стандартный Пуск может быть ещё отключён. Запустите TrueStart-Setup.exe ещё раз, затем удалите TrueStart.
en.ProgramNotStarted=TrueStart could not be started: %1%n%nNothing was removed.
ru.ProgramNotStarted=Не удалось запустить TrueStart: %1%n%nНичего не удалено.

[Tasks]
; Not offered where Start is off already: an empty box would look like a promise to turn it on.
Name: "blockstart"; Description: "{cm:BlockStart}"; GroupDescription: "{cm:Option}"; Flags: unchecked; Check: not StartBlocked

[Files]
Source: "{#Exe}"; Flags: dontcopy
Source: "..\LICENSE"; DestDir: "{#Dir}"; DestName: "LICENSE.txt"
Source: "..\THIRD-PARTY-NOTICES.txt"; DestDir: "{#Dir}"

[Dirs]
; The program creates it first, so without the flag it would not be removed.
Name: "{#Dir}"; Flags: uninsalwaysuninstall

[Code]
var
  BlockFailed: Boolean;

{ The marker the program writes. }
function StartBlocked: Boolean;
begin
  Result := FileExists(ExpandConstant('{#Dir}\start-blocked'));
end;

{ Runs the copy in the temporary folder: the installed one could not delete itself. A failed program has shown its error. }
function RunProgram(const Command: String; var Code: Integer): Boolean;
begin
  Result := Exec(ExpandConstant('{tmp}\truestart.exe'), Command + ' --elevated', '', SW_SHOWNORMAL, ewWaitUntilTerminated, Code);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Page: TOutputProgressWizardPage;
  Code: Integer;
begin
  Page := CreateOutputProgressPage(SetupMessage(msgWizardInstalling), CustomMessage('Installing'));
  Page.Show;
  try
    ExtractTemporaryFile('truestart.exe');
    if not RunProgram('--install', Code) then
      Result := CustomMessage('InstallFailed') + #13#10#13#10 + SysErrorMessage(Code)
    else if Code <> 0 then
      Result := CustomMessage('InstallFailed');
  finally
    Page.Hide;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('blockstart') then
  begin
    WizardForm.StatusLabel.Caption := CustomMessage('Blocking');
    BlockFailed := not RunProgram('--block-system-start', Code) or (Code <> 0);
  end;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = wpSelectTasks then
    WizardForm.NextButton.Caption := SetupMessage(msgButtonInstall)
  else if (CurPageID = wpFinished) and BlockFailed then
    WizardForm.FinishedLabel.Caption := CustomMessage('BlockFailed');
end;

function GetCustomSetupExitCode: Integer;
begin
  if BlockFailed then
    Result := 100;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Exe: String;
  Code: Integer;
begin
  if CurUninstallStep <> usUninstall then
    Exit;
  Exe := ExpandConstant('{#Dir}\truestart.exe');
  if not FileExists(Exe) then
  begin
    { Removed by hand with --uninstall --elevated: only the entry is left. }
    if not StartBlocked and not FileExists(ExpandConstant('{#Dir}\truestart-helper.exe')) then
      Exit;
    SuppressibleMsgBox(CustomMessage('ProgramMissing'), mbCriticalError, MB_OK, IDOK);
    Abort;
  end;
  { Abort keeps the uninstaller and the entry in Settings, so that the user can try again. }
  if not CopyFile(Exe, ExpandConstant('{tmp}\truestart.exe'), False) then
    Code := DLLGetLastError
  else if RunProgram('--uninstall', Code) then
  begin
    if Code <> 0 then
      Abort;
    Exit;
  end;
  SuppressibleMsgBox(FmtMessage(CustomMessage('ProgramNotStarted'), [SysErrorMessage(Code)]), mbCriticalError, MB_OK, IDOK);
  Abort;
end;
