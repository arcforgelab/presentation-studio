Unicode true
RequestExecutionLevel user
ManifestSupportedOS all
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "Win\WinNT.nsh"
!include "Win\WinError.nsh"
!include "Sections.nsh"
!include "nsDialogs.nsh"
!include "FileFunc.nsh"
!include "WordFunc.nsh"

!define APP "Ekkya Studio"
!define SETUP_REVISION 5
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\ru.ekkya.Studio"
!define OWNER "ru.ekkya.Studio.user.v1"
!define ROOT "$LOCALAPPDATA\Programs\Ekkya Studio"
!define ALTERNATE "$LOCALAPPDATA\Programs\Ekkya Studio (x64)"
Var FolderState
Var PrevDir
Var PrevVersion
Var SetupText
Var ActionLabel
Var FolderInput
Var FreeLabel
Var AfterLabel
Var VersionLabel
Var ErrorLabel
Var DiskFree
Var DiskAfter
Var FolderError
Var NextButton
!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${SIDEBAR}"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "${SIDEBAR}"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\presenter.exe"
!define MUI_FINISHPAGE_RUN_NOTCHECKED
!define MUI_FINISHPAGE_NOREBOOTSUPPORT
!define MUI_LANGDLL_REGISTRY_ROOT HKCU
!define MUI_LANGDLL_REGISTRY_KEY "Software\ru.ekkya.Studio"
!define MUI_LANGDLL_REGISTRY_VALUENAME "InstallerLanguage"
!define MUI_WELCOMEPAGE_TEXT "$SetupText"
!define MUI_FINISHPAGE_TEXT "$(Ready)"
Name "${APP} ${VERSION}"
Caption "${APP}"
OutFile "${DEST}"
InstallDir "${ROOT}"
BrandingText "${APP}  ${VERSION}  r${SETUP_REVISION}"
VIProductVersion "${VERSION}.${SETUP_REVISION}"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "Ekkya Studio Setup"
VIAddVersionKey "FileVersion" "${VERSION}.${SETUP_REVISION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Ekkya Studio"
SetCompressor /SOLID lzma
SetCompressorDictSize 32
SetDatablockOptimize on
ShowInstDetails nevershow
ShowUninstDetails nevershow
!define MUI_PAGE_CUSTOMFUNCTION_PRE PrepareWelcome
!insertmacro MUI_PAGE_WELCOME
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE SelectDestination
!insertmacro MUI_PAGE_COMPONENTS
Page custom ChooseFolder AcceptFolder
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Russian"

LangString Welcome ${LANG_ENGLISH} "Install Ekkya Studio for the current user.$\r$\n$\r$\nThe editor, audience and stage displays, and offline media engine are included. Your presentations and settings will stay in place.$\r$\n$\r$\nBefore updating, finish your event and stop the show in the application."
LangString Welcome ${LANG_RUSSIAN} "Мастер установит Ekkya Studio для текущего пользователя.$\r$\n$\r$\nВ комплекте редактор, вывод для зала и сцены и медиадвижок. Презентации и настройки сохранятся.$\r$\n$\r$\nПеред обновлением завершите мероприятие и остановите показ в приложении."
LangString Ready ${LANG_ENGLISH} "Ekkya Studio is available from the Start menu. To explore local examples, choose Load Sample Content from the Help menu."
LangString Ready ${LANG_RUSSIAN} "Ekkya Studio доступна в меню «Пуск». Чтобы посмотреть примеры, откройте меню «Справка» и выберите «Загрузить пробный контент»."
LangString System ${LANG_ENGLISH} "Windows 10 or later (64-bit) is required."
LangString System ${LANG_RUSSIAN} "Нужна 64-разрядная Windows 10 или новее."
LangString Busy ${LANG_ENGLISH} "Ekkya Studio is running, or the installation folder is unavailable. Stop the show and close the editor, then try again."
LangString Busy ${LANG_RUSSIAN} "Ekkya Studio открыта или папка установки недоступна. Остановите показ, закройте редактор и повторите попытку."
LangString UseAlternate ${LANG_ENGLISH} "This folder is already in use.$\r$\n${ROOT}$\r$\n$\r$\nIts files will stay in place. Install Ekkya Studio in this folder instead?$\r$\n${ALTERNATE}"
LangString UseAlternate ${LANG_RUSSIAN} "Папка уже занята.$\r$\n${ROOT}$\r$\n$\r$\nФайлы останутся на месте. Установить Ekkya Studio в соседнюю папку?$\r$\n${ALTERNATE}"
LangString Foreign ${LANG_ENGLISH} "Setup cannot verify the installation folder.$\r$\n$INSTDIR$\r$\n$\r$\nNo files were overwritten. Check the contents of this folder before trying again."
LangString Foreign ${LANG_RUSSIAN} "Мастер не смог проверить папку установки.$\r$\n$INSTDIR$\r$\n$\r$\nФайлы сохранены. Проверьте содержимое папки перед повторной попыткой."
LangString Core ${LANG_ENGLISH} "Editor, displays and media engine"
LangString Core ${LANG_RUSSIAN} "Редактор, вывод и медиадвижок"
LangString Desktop ${LANG_ENGLISH} "Desktop shortcut"
LangString Desktop ${LANG_RUSSIAN} "Ярлык на рабочем столе"
LangString CoreDesc ${LANG_ENGLISH} "Install all application files and a Start menu shortcut."
LangString CoreDesc ${LANG_RUSSIAN} "Установить все файлы приложения и добавить ярлык в меню «Пуск»."
LangString DesktopDesc ${LANG_ENGLISH} "Add an Ekkya Studio shortcut to your desktop."
LangString DesktopDesc ${LANG_RUSSIAN} "Добавить значок Ekkya Studio на рабочий стол."
LangString Failed ${LANG_ENGLISH} "Setup could not finish. Check the free disk space and write permissions."
LangString Failed ${LANG_RUSSIAN} "Завершить установку не удалось. Проверьте свободное место и разрешение на запись."
LangString Prepare ${LANG_ENGLISH} "Preparing video and audio components…"
LangString Prepare ${LANG_RUSSIAN} "Подготовка видео и аудио…"
LangString PrepareLater ${LANG_ENGLISH} "Media preparation will be retried at application startup. The first video may take longer to load."
LangString PrepareLater ${LANG_RUSSIAN} "Подготовка медиа продолжится при запуске программы. Первое видео может открываться дольше обычного."
LangString FolderTitle ${LANG_RUSSIAN} "Папка установки"
LangString FolderTitle ${LANG_ENGLISH} "Installation folder"
LangString FolderExplain ${LANG_RUSSIAN} "Выберите папку для Ekkya Studio. Библиотека и настройки хранятся отдельно."
LangString FolderExplain ${LANG_ENGLISH} "Choose a folder for Ekkya Studio. Your library and preferences stay separate."
LangString Browse ${LANG_RUSSIAN} "Обзор…"
LangString Browse ${LANG_ENGLISH} "Browse…"
LangString Required ${LANG_RUSSIAN} "Размер программы      ${SIZE_MB} МиБ"
LangString Required ${LANG_ENGLISH} "Application size      ${SIZE_MB} MiB"
LangString Free ${LANG_RUSSIAN} "Свободно сейчас         $DiskFree МиБ"
LangString Free ${LANG_ENGLISH} "Free now                     $DiskFree MiB"
LangString After ${LANG_RUSSIAN} "Останется около           $DiskAfter МиБ"
LangString After ${LANG_ENGLISH} "Free after install ≈     $DiskAfter MiB"
LangString NoSpace ${LANG_RUSSIAN} "Недостаточно свободного места. Выберите другой диск."
LangString NoSpace ${LANG_ENGLISH} "Not enough free space. Choose a different drive."
LangString BadFolder ${LANG_RUSSIAN} "Выберите доступную пустую папку или папку установленной Ekkya Studio."
LangString BadFolder ${LANG_ENGLISH} "Choose a writable, empty folder or your existing Ekkya Studio folder."
LangString TooLong ${LANG_RUSSIAN} "Путь слишком длинный. Выберите папку ближе к корню диска."
LangString TooLong ${LANG_ENGLISH} "The path is too long. Choose a shorter folder name."
LangString Upgrade ${LANG_RUSSIAN} "Найдена Ekkya Studio $PrevVersion. Обновить до ${VERSION}?"
LangString Upgrade ${LANG_ENGLISH} "Ekkya Studio $PrevVersion is installed. Update to ${VERSION}?"
LangString Same ${LANG_RUSSIAN} "Версия ${VERSION} уже установлена. Переустановить?"
LangString Same ${LANG_ENGLISH} "Version ${VERSION} is already installed. Reinstall it?"
LangString Older ${LANG_RUSSIAN} "Установлена более новая версия $PrevVersion. Установка отменена."
LangString Older ${LANG_ENGLISH} "A newer version ($PrevVersion) is installed. Setup will close."
LangString InstallVerb ${LANG_RUSSIAN} "Установить"
LangString InstallVerb ${LANG_ENGLISH} "Install"
LangString UpdateVerb ${LANG_RUSSIAN} "Обновить"
LangString UpdateVerb ${LANG_ENGLISH} "Update"
LangString ReinstallVerb ${LANG_RUSSIAN} "Переустановить"
LangString ReinstallVerb ${LANG_ENGLISH} "Reinstall"
LangString Copy ${LANG_RUSSIAN} "В новой папке будет отдельная копия. Ярлыки укажут на неё."
LangString Copy ${LANG_ENGLISH} "A separate copy will be installed here. Shortcuts will point to it."

; A failed first run of the original GUI could leave just a zero-byte
; .ekkya-install. Only an otherwise empty directory can recover this way.
; Reject drive roots, relative paths, network shares and junctions. The owner
; check still applies to every non-empty folder, including custom locations.
!macro FolderCheck PREFIX
Function ${PREFIX}CheckFolder
  StrCpy $FolderState "conflict"
  StrCpy $0 "$INSTDIR" 2 1
  StrCmp $0 ":\" 0 done
  ; The NSIS GetFullPathName instruction also looks up long file names and
  ; can fail on a new destination. The OS call only normalizes the path.
  System::Call 'kernel32::GetFullPathNameW(w "$INSTDIR",i ${NSIS_MAX_STRLEN},w .r0,p 0)i.r1'
  StrCmp $1 0 done
  StrCmp $0 "$INSTDIR" 0 done
  StrLen $1 "$INSTDIR"
  IntCmp $1 3 done done
  StrCpy $4 "$INSTDIR"
  ancestor:
    System::Call 'kernel32::GetFileAttributesW(w r4) i.r0'
    ${If} $0 != -1
    ${AndIf} $0 & ${FILE_ATTRIBUTE_REPARSE_POINT}
      Goto done
    ${EndIf}
    ${GetParent} "$4" $4
    StrLen $1 $4
    IntCmp $1 3 checkRoot checkRoot ancestor
  checkRoot:
  System::Call 'kernel32::GetFileAttributesW(w "$INSTDIR") i.r0 ?e'
  Pop $1
  ${If} $0 = -1
    StrCmp $1 ${ERROR_FILE_NOT_FOUND} available
    StrCmp $1 ${ERROR_PATH_NOT_FOUND} available
    Goto inaccessible
  ${EndIf}
  ${If} $0 & ${FILE_ATTRIBUTE_REPARSE_POINT}
  ${OrIfNot} $0 & ${FILE_ATTRIBUTE_DIRECTORY}
    Goto done
  ${EndIf}
  System::Call 'kernel32::GetFileAttributesW(w "$INSTDIR\.ekkya-install") i.r0 ?e'
  Pop $1
  ${If} $0 = -1
    StrCmp $1 ${ERROR_FILE_NOT_FOUND} checkEmpty inaccessible
  ${EndIf}
  ${If} $0 & ${FILE_ATTRIBUTE_REPARSE_POINT}
  ${OrIf} $0 & ${FILE_ATTRIBUTE_DIRECTORY}
    Goto done
  ${EndIf}
  ClearErrors
  FileOpen $0 "$INSTDIR\.ekkya-install" r
  IfErrors inaccessible
  FileSeek $0 0 END $1
  StrLen $3 "${OWNER}"
  ${If} $1 == $3
    FileSeek $0 0 SET
    FileRead $0 $2
  ${EndIf}
  FileClose $0
  IfErrors inaccessible
  StrCmp $1 0 checkEmpty
  StrCmp $1 $3 0 done
  StrCmpS $2 "${OWNER}" 0 done
  StrCpy $FolderState "managed"
  Goto done

  checkEmpty:
  ; A wildcard alone matches even "." and "..". Count hidden files and
  ; subdirectories too. The marker, if present, was verified empty above.
  ClearErrors
  FindFirst $0 $1 "$INSTDIR\*"
  IfErrors inaccessible
  nextEntry:
    StrCmp $1 "." skip
    StrCmp $1 ".." skip
    StrCmp $1 ".ekkya-install" skip
    FindClose $0
    Goto done
  skip:
    FindNext $0 $1
    IfErrors 0 nextEntry
    FindClose $0
  available:
    StrCpy $FolderState "available"
    Goto done
  inaccessible:
    StrCpy $FolderState "inaccessible"
  done:
    ClearErrors
FunctionEnd
!macroend
!insertmacro FolderCheck ""
!insertmacro FolderCheck "un."

; Keep the managed location on upgrade. The next page lets the user edit
; the path. Retain the previous safe alternative for a busy default path.
Function SelectDestination
  Call CheckFolder
  StrCmp $INSTDIR "${ROOT}" checkDefault
  IfSilent checkDefault ready
  checkDefault:
  StrCmp $FolderState "inaccessible" denied
  StrCmp $FolderState "conflict" 0 ready
  StrCmp $INSTDIR "${ALTERNATE}" conflict
  IfSilent conflict
  StrCpy $INSTDIR "${ALTERNATE}"
  Call CheckFolder
  ; If both suggested paths are busy, the folder page must still let the
  ; user browse to an empty folder. Silent mode already exited above.
  StrCmp $FolderState "inaccessible" manual
  StrCmp $FolderState "conflict" manual
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "$(UseAlternate)" /SD IDNO IDYES ready
    StrCpy $INSTDIR "${ROOT}"
    Abort
  manual:
    StrCpy $INSTDIR "${ROOT}"
    Goto ready
  conflict:
    MessageBox MB_OK|MB_ICONSTOP "$(Foreign)" /SD IDOK
    SetErrorLevel 5
    Abort
  denied:
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(Busy)" /SD IDOK
    SetErrorLevel 32
    Abort
  ready:
    SetErrorLevel 0
FunctionEnd

Function SpaceAndLocation
  StrCpy $FolderError "$(BadFolder)"
  StrCpy $DiskFree ""
  StrCpy $DiskAfter ""
  StrCpy $ActionLabel "$(InstallVerb)"
  StrLen $4 "$INSTDIR"
  ${If} $4 > ${MAX_PATH_PREFIX}
    StrCpy $FolderError "$(TooLong)"
    Return
  ${EndIf}
  Call CheckFolder
  ${If} $FolderState != "available"
  ${AndIf} $FolderState != "managed"
    Return
  ${EndIf}
  StrCpy $4 "$INSTDIR"
  FindVolume:
    System::Call 'kernel32::GetFileAttributesW(w r4) i.r0'
    ${If} $0 == -1
      ${GetParent} "$4" $4
      StrLen $1 $4
      ${If} $1 <= 2
        StrCpy $4 "$INSTDIR" 3
        Goto ReadVolume
      ${EndIf}
      Goto FindVolume
    ${EndIf}
  ReadVolume:
    System::Call 'kernel32::GetDiskFreeSpaceExW(w r4, *l .r5, p 0, p 0) i.r6'
    StrCmp $6 0 end
    System::Int64Op $5 / 1048576
    Pop $DiskFree
    StrCpy $7 0
    ${If} $PrevDir == $INSTDIR
    ${AndIf} $FolderState == "managed"
      ReadRegDWORD $7 HKCU "${KEY}" "EstimatedSize"
      IfErrors 0 +2
        StrCpy $7 0
      IntOp $7 $7 / 1024
      ${If} $7 < 0
        StrCpy $7 0
      ${EndIf}
      StrCpy $ActionLabel "$(UpdateVerb)"
      StrCmp $PrevVersion "${VERSION}" 0 +2
        StrCpy $ActionLabel "$(ReinstallVerb)"
    ${EndIf}
    IntOp $DiskAfter $DiskFree - ${SIZE_MB}
    IntOp $DiskAfter $DiskAfter + $7
    StrCpy $FolderError ""
    ; Staging takes space even if a previous release is being replaced.
    ${If} $DiskFree < ${SIZE_MB}
      StrCpy $FolderError "$(NoSpace)"
    ${EndIf}
    end:
    ClearErrors
FunctionEnd

Function RefreshFolder
  ${NSD_GetText} $FolderInput $INSTDIR
  Call SpaceAndLocation
  ${NSD_SetText} $ErrorLabel "$FolderError"
  ${NSD_SetText} $VersionLabel "Ekkya Studio  ${VERSION}"
  ${If} $PrevDir != ""
    ${If} $PrevDir == $INSTDIR
      ${If} $PrevVersion == "${VERSION}"
        ${NSD_SetText} $VersionLabel "$(Same)"
      ${Else}
        ${NSD_SetText} $VersionLabel "$(Upgrade)"
      ${EndIf}
    ${Else}
      ${NSD_SetText} $VersionLabel "$(Copy)"
    ${EndIf}
  ${EndIf}
  ${If} $DiskFree == ""
    ${NSD_SetText} $FreeLabel ""
    ${NSD_SetText} $AfterLabel ""
  ${Else}
    ${NSD_SetText} $FreeLabel "$(Free)"
    ${NSD_SetText} $AfterLabel "$(After)"
  ${EndIf}
  SendMessage $NextButton ${WM_SETTEXT} 0 "STR:$ActionLabel"
  ${If} $FolderError == ""
    EnableWindow $NextButton 1
  ${Else}
    EnableWindow $NextButton 0
  ${EndIf}
FunctionEnd

Function BrowseFolder
  nsDialogs::SelectFolderDialog "$(FolderTitle)" "$INSTDIR"
  Pop $0
  StrCmp $0 "error" done
  ${NSD_SetText} $FolderInput "$0"
  Call RefreshFolder
  done:
FunctionEnd

Function ChooseFolder
  !insertmacro MUI_HEADER_TEXT "$(FolderTitle)" "$(FolderExplain)"
  nsDialogs::Create 1018
  Pop $0
  StrCmp $0 "error" 0 +2
    Abort
  GetDlgItem $NextButton $HWNDPARENT 1
  ${NSD_CreateLabel} 0 0 100% 20u ""
  Pop $VersionLabel
  ${NSD_CreateDirRequest} 0 23u 75% 14u "$INSTDIR"
  Pop $FolderInput
  ${NSD_CreateBrowseButton} 77% 22u 23% 16u "$(Browse)"
  Pop $1
  ${NSD_OnClick} $1 BrowseFolder
  ${NSD_CreateLabel} 0 53u 100% 13u "$(Required)"
  Pop $1
  ${NSD_CreateLabel} 0 70u 100% 13u ""
  Pop $FreeLabel
  ${NSD_CreateLabel} 0 87u 100% 13u ""
  Pop $AfterLabel
  ${NSD_CreateLabel} 0 109u 100% 27u ""
  Pop $ErrorLabel
  SetCtlColors $ErrorLabel 0xA32020 transparent
  ${NSD_OnChange} $FolderInput RefreshFolder
  Call RefreshFolder
  nsDialogs::Show
FunctionEnd

Function AcceptFolder
  Call RefreshFolder
  StrCmp $FolderError "" ready
    MessageBox MB_ICONSTOP|MB_OK "$FolderError"
    Abort
  ready:
FunctionEnd

!macro CheckUnlocked FILE
  ${If} ${FileExists} "$INSTDIR\${FILE}"
    ClearErrors
    System::Call 'kernel32::CreateFileW(w "$INSTDIR\${FILE}", i 0x40000000, i 0, p 0, i 3, i 0, p 0)p.r0'
    StrCmp $0 -1 busy
    System::Call 'kernel32::CloseHandle(p r0)'
  ${EndIf}
!macroend

!macro CheckOwner PREFIX
  Call ${PREFIX}CheckFolder
  StrCmp $FolderState "inaccessible" busy
  !if "${PREFIX}" == ""
    StrCmp $FolderState "available" accepted
  !endif
  StrCmp $FolderState "managed" 0 unrelated
  !insertmacro CheckUnlocked "presenter.exe"
  !insertmacro CheckUnlocked "presenter-runtime.exe"
  !insertmacro CheckUnlocked "presenter-media-worker.exe"
  Goto accepted
  busy:
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(Busy)" /SD IDOK
    SetErrorLevel 32
    Abort
  unrelated:
    MessageBox MB_OK|MB_ICONSTOP "$(Foreign)" /SD IDOK
    SetErrorLevel 5
    Abort
  accepted:
!macroend

; NSIS applies the language picked by MUI_LANGDLL_DISPLAY when .onInit
; returns. Resolve all greeting strings in the page callback, including
; when the previous installation already has a saved language.
Function PrepareWelcome
  StrCpy $SetupText "$(Welcome)"
  ${If} $PrevVersion != ""
    ${If} $PrevVersion == "${VERSION}"
      StrCpy $SetupText "$(Same)$\r$\n$\r$\n$(Welcome)"
    ${Else}
      StrCpy $SetupText "$(Upgrade)$\r$\n$\r$\n$(Welcome)"
    ${EndIf}
  ${EndIf}
FunctionEnd

Function .onInit
  SetShellVarContext current
  SetRegView 64
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONSTOP "$(System)" /SD IDOK
    SetErrorLevel 1150
    Abort
  ${EndIf}
  IfSilent done
    !insertmacro MUI_LANGDLL_DISPLAY
  done:
    ; /D= is the last, unquoted native NSIS option. Support a quoted /DIR=
    ; as well for launchers that always quote a path containing spaces.
    ${GetParameters} $0
    ClearErrors
    ${GetOptions} "$0" "/DIR=" $1
    IfErrors +2
      StrCpy $INSTDIR "$1"
    StrCpy $8 "$INSTDIR"
    ReadRegStr $PrevDir HKCU "${KEY}" "InstallLocation"
    StrCmp $PrevDir "" ready
    StrCpy $INSTDIR "$PrevDir"
    Call CheckFolder
    StrCmp $FolderState "managed" managed
    StrCpy $PrevDir ""
    StrCpy $INSTDIR "$8"
    Goto ready
  managed:
    ReadRegStr $PrevVersion HKCU "${KEY}" "DisplayVersion"
    StrCmp $PrevVersion "" ready
    ${VersionCompare} "$PrevVersion" "${VERSION}" $0
    ${If} $0 == 1
      MessageBox MB_ICONEXCLAMATION|MB_OK "$(Older)" /SD IDOK
      SetErrorLevel 1638
      Abort
    ${EndIf}
    StrCmp $8 "${ROOT}" ready
    StrCpy $INSTDIR "$8"
  ready:
    ; A first-time language lookup can leave the NSIS error flag set.
    ClearErrors
FunctionEnd

Function un.onInit
  SetShellVarContext current
  SetRegView 64
  !insertmacro MUI_UNGETLANGUAGE
  ReadRegStr $0 HKCU "${KEY}" "InstallLocation"
  StrCmp $0 $INSTDIR +3
    SetErrorLevel 5
    Abort
  !insertmacro CheckOwner "un."
FunctionEnd

Section "$(Core)" SEC_CORE
  SectionIn RO
  ${If} ${Silent}
    Call SelectDestination
  ${EndIf}
  !insertmacro CheckOwner ""
  Call SpaceAndLocation
  ${If} $FolderError != ""
    MessageBox MB_OK|MB_ICONSTOP "$FolderError" /SD IDOK
    SetErrorLevel 112
    Abort
  ${EndIf}
  ClearErrors
  SetOutPath "$INSTDIR"
  IfErrors failed
  ${If} $FolderState == "available"
    ; Never truncate the owner of an existing installation. Append only
    ; to a new or empty marker and verify it before extracting any files.
    ClearErrors
    FileOpen $0 "$INSTDIR\.ekkya-install" a
    IfErrors failed
    FileSeek $0 0 END $1
    ${If} $1 == 0
      FileWrite $0 "${OWNER}"
    ${EndIf}
    FileClose $0
    IfErrors failed
    Call CheckFolder
    StrCmp $FolderState "managed" 0 failed
  ${EndIf}
  SetOverwrite on
  ClearErrors
  File /r "${SOURCE}\*.*"
  IfErrors failed
  ; Populate the per-user plugin registry while the wizard still owns the
  ; new installation. This helper never opens a show or operator workspace.
  DetailPrint "$(Prepare)"
  nsExec::Exec /TIMEOUT=120000 '"$INSTDIR\presenter-runtime.exe" --prepare-media'
  Pop $0
  StrCmp $0 "0" prepared
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(PrepareLater)" /SD IDOK
  prepared:
  ClearErrors
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  IfErrors failed
  CreateShortCut "$SMPROGRAMS\Ekkya Studio.lnk" "$INSTDIR\presenter.exe" "" "$INSTDIR\presenter.exe" 0
  WriteRegStr HKCU "${KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${KEY}" "Publisher" "${APP}"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\presenter.exe,0"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${KEY}" "EstimatedSize" ${SIZE_KB}
  IfErrors failed
  Goto complete
  failed:
  MessageBox MB_OK|MB_ICONSTOP "$(Failed)" /SD IDOK
  SetErrorLevel 1
  Abort
  complete:
SectionEnd

Section "$(Desktop)" SEC_DESKTOP
  SetOutPath "$INSTDIR"
  CreateShortCut "$DESKTOP\Ekkya Studio.lnk" "$INSTDIR\presenter.exe" "" "$INSTDIR\presenter.exe" 0
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_CORE} "$(CoreDesc)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_DESKTOP} "$(DesktopDesc)"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  Delete "$SMPROGRAMS\Ekkya Studio.lnk"
  Delete "$DESKTOP\Ekkya Studio.lnk"
  !include "${MANIFEST}"
  Delete "$INSTDIR\.ekkya-install"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${KEY}"
  DeleteRegKey HKCU "Software\ru.ekkya.Studio"
SectionEnd
