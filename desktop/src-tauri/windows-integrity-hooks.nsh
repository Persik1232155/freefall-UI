!define FREEFALL_INSTALL_ROOT_MAX 0
!macro NSIS_HOOK_PREINSTALL
  Push $0
  StrLen $0 $INSTDIR
  IntCmp $0 ${FREEFALL_INSTALL_ROOT_MAX} ff_install_path_valid ff_install_path_valid ff_install_path_invalid
ff_install_path_invalid:
  DetailPrint "The selected folder is too long for verified Freefall runtime files."
  IfSilent ff_install_path_abort
  MessageBox MB_ICONSTOP|MB_OK "This installation folder is too long for some required files. Rerun setup and choose a shorter ordinary local folder under your user profile."
ff_install_path_abort:
  Pop $0
  SetErrorLevel 43
  Abort
ff_install_path_valid:
  StrCpy $0 0
ff_prior_uninstall_wait:
  IfFileExists "$INSTDIR\uninstall.exe" 0 ff_prior_uninstall_done
  IfFileExists "$INSTDIR\freefall-desktop.exe" ff_prior_uninstall_done 0
  IntCmp $0 30 ff_prior_uninstall_failed 0 ff_prior_uninstall_failed
  Sleep 1000
  IntOp $0 $0 + 1
  Goto ff_prior_uninstall_wait
ff_prior_uninstall_failed:
  DetailPrint "A previous Freefall uninstall is incomplete. Finish it and retry setup."
  IfSilent ff_prior_uninstall_abort
  MessageBox MB_ICONSTOP|MB_OK "A previous Freefall uninstall is incomplete. Finish it and retry this verified installer."
ff_prior_uninstall_abort:
  Pop $0
  SetErrorLevel 41
  Abort
ff_prior_uninstall_done:
  Pop $0
!macroend

!macro NSIS_HOOK_POSTINSTALL
  Push $0
  Push $1
  Push $2
  StrCpy $0 0
  StrCpy $2 0
ff_installed_verify:
  ClearErrors
  ExecWait '"$INSTDIR\freefall-desktop.exe" --verify-installed-runtime' $1
  IfErrors ff_installed_verify_retry
  IntCmp $1 0 ff_installed_verify_positive ff_installed_verify_retry ff_installed_verify_retry
ff_installed_verify_positive:
  IntOp $2 $2 + 1
  IntCmp $2 2 ff_installed_verify_done ff_installed_verify_delay ff_installed_verify_done
ff_installed_verify_retry:
  StrCpy $2 0
  IntOp $0 $0 + 1
  IntCmp $0 5 ff_installed_verify_failed 0 ff_installed_verify_failed
ff_installed_verify_delay:
  Sleep 1000
  Goto ff_installed_verify
ff_installed_verify_failed:
  DetailPrint "Installed Freefall runtime failed integrity verification."
  IfSilent ff_installed_verify_abort
  MessageBox MB_ICONSTOP|MB_OK "Installed Freefall files could not be verified. No task can start. Finish any previous uninstall and retry this verified installer."
ff_installed_verify_abort:
  Pop $2
  Pop $1
  Pop $0
  SetErrorLevel 42
  Abort
ff_installed_verify_done:
  DetailPrint "Installed Freefall runtime integrity verified."
  Pop $2
  Pop $1
  Pop $0
!macroend
