@echo off
chcp 65001 >nul
echo Registrando Rata (Rattle Compressor) en el menu contextual de Windows...
"%~dp0RattleZip.exe" --install-menu
echo.
echo [LISTO] Ya puedes hacer clic derecho sobre archivos, carpetas o el Escritorio.
pause
