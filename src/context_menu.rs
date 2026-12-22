// Copyright 2026
// Windows Explorer & Desktop Right-Click Context Menu Integration (HKCU\Software\Classes)
// Supports both Spanish (ES) and English (EN) without requiring Administrator elevation.

use std::path::{Path, PathBuf};
use std::process::Command;

use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

const PROG_ID: &str = "RattleZip.Archive";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiLang {
    Es,
    En,
}

impl UiLang {
    pub fn code(self) -> &'static str {
        match self {
            Self::Es => "es",
            Self::En => "en",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "en" | "eng" | "english" => Some(Self::En),
            "es" | "esp" | "spanish" | "espanol" => Some(Self::Es),
            _ => None,
        }
    }
}

/// Reads persisted UI language preference from `HKCU\Software\RattleZip`, defaulting to Spanish.
pub fn load_saved_lang() -> UiLang {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey(r"Software\RattleZip") {
        if let Ok(code) = key.get_value::<String, _>("Language") {
            if let Some(l) = UiLang::from_str_opt(&code) {
                return l;
            }
        }
    }
    UiLang::Es
}

/// Saves UI language preference in `HKCU\Software\RattleZip`.
pub fn save_lang(lang: UiLang) {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((key, _)) = hkcu.create_subkey(r"Software\RattleZip") {
        let _ = key.set_value("Language", &lang.code());
    }
}

/// Checks whether the Rattle right-click context menu is currently installed for the user.
pub fn is_context_menu_installed() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.open_subkey(r"Software\Classes\*\shell\RattleZip.Compress")
        .is_ok()
        && hkcu
            .open_subkey(r"Software\Classes\Directory\shell\RattleZip.CompressDir")
            .is_ok()
}

/// Returns the exe path currently registered in the right-click context menu, if any.
pub fn registered_exe_path() -> Option<String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey(r"Software\Classes\*\shell\RattleZip.Compress\command")
        .ok()?;
    let val: String = key.get_value("").ok()?;
    Some(val)
}

pub fn install_context_menu(exe_path: &Path) -> Result<(), String> {
    install_context_menu_with_lang(exe_path, load_saved_lang())
}

/// Registers Rattle Compressor in the Windows Desktop & File Explorer right-click context menu
/// in the selected language (`UiLang::Es` or `UiLang::En`).
pub fn install_context_menu_with_lang(exe_path: &Path, lang: UiLang) -> Result<(), String> {
    save_lang(lang);
    let exe = exe_path
        .canonicalize()
        .unwrap_or_else(|_| exe_path.to_path_buf());
    let exe_str = exe
        .to_string_lossy()
        .strip_prefix(r"\\?\")
        .unwrap_or(&exe.to_string_lossy())
        .to_string();
    let icon_spec = format!("\"{exe_str}\",0");
    let lflag = format!("--lang {}", lang.code());

    let (
        lbl_comp,
        lbl_comp_max,
        lbl_comp_dir,
        lbl_open_app,
        lbl_archive_type,
        lbl_ext_here,
        lbl_ext_folder,
        lbl_inspect,
        lbl_ext_zlib,
        lbl_sendto,
    ) = match lang {
        UiLang::Es => (
            "Comprimir con Rattle (.rtz)",
            "Comprimir con Rattle (Máxima eficiencia Nivel 10)",
            "Comprimir carpeta con Rattle (.rtz)",
            "Abrir Rattle Compressor",
            "Archivo Comprimido Rattle (.rtz)",
            "Extraer aquí con Rattle",
            "Extraer en carpeta con Rattle",
            "Inspeccionar en Rattle Compressor",
            "Descomprimir flujo Zlib con Rattle",
            "Comprimir juntos con Rattle (.rtz).lnk",
        ),
        UiLang::En => (
            "Compress with Rattle (.rtz)",
            "Compress with Rattle (Max Efficiency Level 10)",
            "Compress folder with Rattle (.rtz)",
            "Open Rattle Compressor",
            "Rattle Compressed Archive (.rtz)",
            "Extract here with Rattle",
            "Extract to folder with Rattle",
            "Inspect in Rattle Compressor",
            "Decompress Zlib stream with Rattle",
            "Compress together with Rattle (.rtz).lnk",
        ),
    };

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (classes, _) = hkcu
        .create_subkey(r"Software\Classes")
        .map_err(|e| format!("Failed opening HKCU\\Software\\Classes: {e}"))?;

    create_shell_verb(
        &classes,
        r"*\shell\RattleZip.Compress",
        lbl_comp,
        &icon_spec,
        &format!("\"{exe_str}\" --context-compress 1 {lflag} \"%1\""),
        Some("NOT System.FileExtension:=\".rtz\""),
    )?;

    create_shell_verb(
        &classes,
        r"*\shell\RattleZip.CompressMax",
        lbl_comp_max,
        &icon_spec,
        &format!("\"{exe_str}\" --context-compress 10 {lflag} \"%1\""),
        Some("NOT System.FileExtension:=\".rtz\""),
    )?;

    create_shell_verb(
        &classes,
        r"Directory\shell\RattleZip.CompressDir",
        lbl_comp_dir,
        &icon_spec,
        &format!("\"{exe_str}\" --context-compress 1 {lflag} \"%1\""),
        None,
    )?;

    create_shell_verb(
        &classes,
        r"Directory\Background\shell\RattleZip.Open",
        lbl_open_app,
        &icon_spec,
        &format!("\"{exe_str}\" {lflag} --workdir \"%V\""),
        None,
    )?;

    let (ext_key, _) = classes
        .create_subkey(".rtz")
        .map_err(|e| format!("Error registering .rtz: {e}"))?;
    ext_key
        .set_value("", &PROG_ID)
        .map_err(|e| format!("Error setting ProgID: {e}"))?;

    let (prog_key, _) = classes
        .create_subkey(PROG_ID)
        .map_err(|e| format!("Error creating ProgID: {e}"))?;
    prog_key
        .set_value("", &lbl_archive_type)
        .map_err(|e| format!("Error describing ProgID: {e}"))?;

    let (def_icon, _) = prog_key
        .create_subkey("DefaultIcon")
        .map_err(|e| format!("Error creating DefaultIcon: {e}"))?;
    def_icon
        .set_value("", &icon_spec)
        .map_err(|e| format!("Error saving DefaultIcon: {e}"))?;

    for prefix in [PROG_ID, r"SystemFileAssociations\.rtz"] {
        create_shell_verb(
            &classes,
            &format!(r"{prefix}\shell\RattleZip.ExtractHere"),
            lbl_ext_here,
            &icon_spec,
            &format!("\"{exe_str}\" --context-extract-here {lflag} \"%1\""),
            None,
        )?;
        create_shell_verb(
            &classes,
            &format!(r"{prefix}\shell\RattleZip.ExtractFolder"),
            lbl_ext_folder,
            &icon_spec,
            &format!("\"{exe_str}\" --context-extract-folder {lflag} \"%1\""),
            None,
        )?;
        create_shell_verb(
            &classes,
            &format!(r"{prefix}\shell\open"),
            lbl_inspect,
            &icon_spec,
            &format!("\"{exe_str}\" {lflag} --open \"%1\""),
            None,
        )?;
    }

    for zext in [r"SystemFileAssociations\.zz", r"SystemFileAssociations\.zlib"] {
        create_shell_verb(
            &classes,
            &format!(r"{zext}\shell\RattleZip.ExtractHere"),
            lbl_ext_zlib,
            &icon_spec,
            &format!("\"{exe_str}\" --context-extract-here {lflag} \"%1\""),
            None,
        )?;
    }

    remove_sendto_shortcuts();
    let _ = create_sendto_shortcut(&exe_str, lbl_sendto, &lflag);

    notify_shell_associations_changed();
    Ok(())
}

/// Removes all Rattle right-click context menu entries from `HKCU\Software\Classes` and `SendTo`.
pub fn uninstall_context_menu() -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(classes) =
        hkcu.open_subkey_with_flags(r"Software\Classes", winreg::enums::KEY_ALL_ACCESS)
    {
        let subkeys_to_remove = [
            r"*\shell\RattleZip.Compress",
            r"*\shell\RattleZip.CompressMax",
            r"Directory\shell\RattleZip.CompressDir",
            r"Directory\Background\shell\RattleZip.Open",
            r"SystemFileAssociations\.rtz\shell\RattleZip.ExtractHere",
            r"SystemFileAssociations\.rtz\shell\RattleZip.ExtractFolder",
            r"SystemFileAssociations\.rtz\shell\open",
            r"SystemFileAssociations\.zz\shell\RattleZip.ExtractHere",
            r"SystemFileAssociations\.zlib\shell\RattleZip.ExtractHere",
            PROG_ID,
            ".rtz",
        ];
        for sk in subkeys_to_remove {
            let _ = classes.delete_subkey_all(sk);
        }
    }

    remove_sendto_shortcuts();
    notify_shell_associations_changed();
    Ok(())
}

fn create_shell_verb(
    classes: &RegKey,
    verb_subkey: &str,
    label: &str,
    icon: &str,
    command: &str,
    applies_to: Option<&str>,
) -> Result<(), String> {
    let (verb_key, _) = classes
        .create_subkey(verb_subkey)
        .map_err(|e| format!("Error creating key {verb_subkey}: {e}"))?;
    verb_key
        .set_value("", &label)
        .map_err(|e| format!("Error writing label in {verb_subkey}: {e}"))?;
    verb_key
        .set_value("MUIVerb", &label)
        .map_err(|e| format!("Error writing MUIVerb in {verb_subkey}: {e}"))?;
    verb_key
        .set_value("Icon", &icon)
        .map_err(|e| format!("Error writing Icon in {verb_subkey}: {e}"))?;

    if let Some(filter) = applies_to {
        verb_key
            .set_value("AppliesTo", &filter)
            .map_err(|e| format!("Error writing AppliesTo in {verb_subkey}: {e}"))?;
    }

    let (cmd_key, _) = verb_key
        .create_subkey("command")
        .map_err(|e| format!("Error creating command in {verb_subkey}: {e}"))?;
    cmd_key
        .set_value("", &command)
        .map_err(|e| format!("Error saving command in {verb_subkey}: {e}"))?;

    Ok(())
}

fn sendto_dir() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(appdata).join(r"Microsoft\Windows\SendTo"))
}

fn remove_sendto_shortcuts() {
    if let Some(dir) = sendto_dir() {
        for name in [
            "Comprimir juntos con Rattle (.rtz).lnk",
            "Compress together with Rattle (.rtz).lnk",
        ] {
            let _ = std::fs::remove_file(dir.join(name));
        }
    }
}

fn create_sendto_shortcut(exe_str: &str, lnk_name: &str, lflag: &str) -> Result<(), String> {
    let Some(dir) = sendto_dir() else {
        return Ok(());
    };
    let lnk_path = dir.join(lnk_name);
    let lnk_escaped = lnk_path.to_string_lossy().replace('\'', "''");
    let exe_escaped = exe_str.replace('\'', "''");
    let ps_script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{lnk_escaped}'); \
         $s.TargetPath = '{exe_escaped}'; \
         $s.Arguments = '--context-compress 1 {lflag}'; \
         $s.IconLocation = '{exe_escaped},0'; \
         $s.Save()"
    );
    let _ = Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_script])
        .status();
    Ok(())
}

/// Calls Win32 `SHChangeNotify` so Desktop and File Explorer refresh context menus & icons immediately.
pub fn notify_shell_associations_changed() {
    unsafe {
        use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            core::ptr::null(),
            core::ptr::null(),
        );
    }
}
