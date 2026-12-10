; Extra NSIS steps for vmix-utility.
;
; The app ships nine .vMixLayout presets for vMix's Layers > Import. They are
; also embedded in the binary, but copying them here means the files are on
; disk right after install, before the app has ever been started.
;
; The target is the same folder the "プリセットフォルダを開く" button opens:
; %APPDATA%\<bundle id>\multiview-presets

!define MULTIVIEW_PRESETS_SRC "${__FILEDIR__}\..\presets"
!define MULTIVIEW_PRESETS_DIR "$APPDATA\${BUNDLEID}\multiview-presets"

!macro NSIS_HOOK_POSTINSTALL
  ; SetOverwrite off keeps files the user already edited or added.
  CreateDirectory "${MULTIVIEW_PRESETS_DIR}"
  SetOutPath "${MULTIVIEW_PRESETS_DIR}"
  SetOverwrite off
  File "${MULTIVIEW_PRESETS_SRC}\*.vMixLayout"
  SetOverwrite on
  SetOutPath "$INSTDIR"
!macroend
