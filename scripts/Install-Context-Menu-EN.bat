@echo off
chcp 65001 >nul
echo Registering Rata (Rattle Compressor) in the Windows right-click context menu (English)...
"%~dp0RattleZip.exe" --install-menu --lang en
echo.
echo [DONE] Right-click any file, folder, or Desktop background to use Rata.
pause
