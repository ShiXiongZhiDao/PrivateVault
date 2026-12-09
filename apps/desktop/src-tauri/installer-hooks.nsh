!macro NSIS_HOOK_POSTUNINSTALL
  ReadRegStr $R0 HKCU "Software\Classes\.pvault" ""
  StrCmp $R0 "" 0 +3
    DeleteRegKey HKCU "Software\Classes\.pvault"
    DeleteRegKey HKCU "Software\Classes\Private Vault Container"
    DeleteRegKey HKCU "Software\Classes\Private Vault Container_backup"
!macroend
