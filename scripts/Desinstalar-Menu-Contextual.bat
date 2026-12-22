@echo off
chcp 65001 >nul
echo Eliminando Rata (Rattle Compressor) del menu contextual de Windows...
"%~dp0RattleZip.exe" --uninstall-menu
echo.
echo [LISTO] Entradas eliminadas del menu contextual.
pause
