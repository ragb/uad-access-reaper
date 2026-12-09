; UAD Access for REAPER
; NSIS installer script, modelled on OSARA's (installer/osara.nsi, GPL v2, NV Access Limited, James Teh).
; Copyright (C) 2026 Rui Batista. License: GNU General Public License version 2.0
;
; Build with tools\build_installer.py, which passes:
;   VERSION (e.g. 0.0.1-alpha), VERSION_NUMBER (0.0.1), OUTFILE, GUIDE (readme.html), DLL (path to reaper_uad_access.dll), COPYRIGHT, PUBLISHER

!include "MUI2.nsh"
!include "x64.nsh"
!include "LogicLib.nsh"
!include "nsDialogs.nsh"

SetCompressor /SOLID LZMA
Unicode true
Name "UAD Access"
Caption "UAD Access ${VERSION} Setup (alpha)"
OutFile "${OUTFILE}"
VIProductVersion "${VERSION_NUMBER}.0"
VIAddVersionKey "ProductName" "UAD Access for REAPER"
VIAddVersionKey "LegalCopyright" "${COPYRIGHT}"
VIAddVersionKey "FileDescription" "UAD Access installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
InstallDir "$APPDATA\REAPER\"

; Everything goes into the user's REAPER folder: no administrator rights needed.
RequestExecutionLevel user
!define MUI_ABORTWARNING

!insertmacro MUI_PAGE_LICENSE "..\COPYING.txt"
Page custom portablePage portablePageLeave
!define MUI_PAGE_CUSTOMFUNCTION_PRE directoryPagePre
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TEXT "UAD Access is installed. This is an alpha version: please report problems.$\r$\n$\r$\nStart REAPER, then assign keys to the UAD Access actions in the Action List.$\r$\n$\r$\nThe user guide is also in the UAD Access folder of your REAPER resource folder (readme.html)."
; Ticked by default: open the user guide in the browser when the installer closes.
!define MUI_FINISHPAGE_SHOWREADME "$INSTDIR\UAD Access\readme.html"
!define MUI_FINISHPAGE_SHOWREADME_TEXT "&Open the user guide"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Var dialog
Var standardRadio
Var portableRadio
Var portable

Function .onInit
	; Only a 64-bit DLL is built; it needs 64-bit Windows and 64-bit REAPER.
	${IfNot} ${RunningX64}
		MessageBox MB_OK|MB_ICONSTOP "UAD Access needs 64-bit Windows and 64-bit REAPER." /SD IDOK
		SetErrorLevel 2
		Quit
	${EndIf}
	; Checked here rather than on the first page (as OSARA does) so a silent install (/S)
	; also stops instead of failing on the DLL REAPER has loaded.
	FindWindow $0 "REAPERwnd"
	${If} $0 <> 0
		MessageBox MB_OK|MB_ICONEXCLAMATION \
			"UAD Access cannot be installed while REAPER is running. Please close REAPER then run this installer again." /SD IDOK
		SetErrorLevel 2
		Quit
	${EndIf}
FunctionEnd

Function portablePage
	nsDialogs::Create 1018
	Pop $dialog
	${If} $dialog == error
		Abort
	${EndIf}
	${NSD_CreateLabel} 0% 0% 100% 10% "Install into a standard or portable installation of REAPER?"
	Pop $0
	${NSD_CreateRadioButton} 10% 20% 50% 10% "&Standard installation"
	Pop $standardRadio
	${NSD_CreateRadioButton} 10% 40% 50% 10% "&Portable installation"
	Pop $portableRadio
	${If} $portable = ${BST_CHECKED}
		${NSD_Check} $portableRadio
		${NSD_Uncheck} $standardRadio
		${NSD_SetFocus} $portableRadio
	${Else}
		${NSD_Check} $standardRadio
		${NSD_Uncheck} $portableRadio
		${NSD_SetFocus} $standardRadio
	${EndIf}
	nsDialogs::Show
FunctionEnd

Function portablePageLeave
	${NSD_GetState} $portableRadio $portable
	${Unless} $portable = ${BST_CHECKED}
		StrCpy $INSTDIR "$APPDATA\REAPER\"
	${EndIf}
FunctionEnd

Function directoryPagePre
	${Unless} $portable = ${BST_CHECKED}
		Abort
	${EndIf}
FunctionEnd

Section "UAD Access extension" SecPlugin
	SectionIn RO
	SetOutPath "$INSTDIR\UserPlugins"
	File "${DLL}"
	SetOutPath "$INSTDIR\UAD Access"
	; The user guide as HTML, made by tools\build_guide.py (build_installer.py passes GUIDE).
	File "/oname=readme.html" "${GUIDE}"
	; Earlier versions installed the Markdown file.
	Delete "$INSTDIR\UAD Access\readme.md"
	File "..\COPYING.txt"
	${Unless} $portable = ${BST_CHECKED}
		WriteUninstaller "$INSTDIR\UAD Access\uninstall.exe"
		WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\UAD Access" "DisplayName" "UAD Access for REAPER"
		WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\UAD Access" "DisplayVersion" "${VERSION}"
		WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\UAD Access" "Publisher" "${PUBLISHER}"
		WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\UAD Access" "UninstallString" "$\"$INSTDIR\UAD Access\uninstall.exe$\""
		WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\UAD Access" "NoModify" 1
		WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\UAD Access" "NoRepair" 1
	${EndIf}
SectionEnd

Function un.onInit
	FindWindow $0 "REAPERwnd"
	${If} $0 <> 0
		MessageBox MB_OK|MB_ICONEXCLAMATION \
			"UAD Access cannot be uninstalled while REAPER is running. Please close REAPER then run the uninstaller again." /SD IDOK
		SetErrorLevel 2
		Quit
	${EndIf}
FunctionEnd

Section "Uninstall"
	; $INSTDIR is the "UAD Access" folder the uninstaller runs from.
	Delete "$INSTDIR\..\UserPlugins\reaper_uad_access.dll"
	Delete "$INSTDIR\readme.html"
	Delete "$INSTDIR\readme.md"
	Delete "$INSTDIR\COPYING.txt"
	Delete "$INSTDIR\uninstall.exe"
	RMDir "$INSTDIR"
	DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\UAD Access"
SectionEnd
