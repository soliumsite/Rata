// Copyright 2026
// Windows Explorer & Desktop Right-Click Context Menu Integration (HKCU\Software\Classes)
// Supports Dual Engine (Zstd Turbo + Rattle Verified + Universal .tar.zst) in ES & EN.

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

pub fn save_lang(lang: UiLang) {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((key, _)) = hkcu.create_subkey(r"Software\RattleZip") {
        let _ = key.set_value("Language", &lang.code());
    }
}

pub fn is_context_menu_installed() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.open_subkey(r"Software\Classes\*\shell\RattleZip.Compress")
        .is_ok()
        && hkcu
            .open_subkey(r"Software\Classes\Directory\shell\RattleZip.CompressDir")
            .is_ok()
}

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
        lbl_comp_zstd,
        lbl_comp_ultra,
        lbl_comp_rattle,
        lbl_comp_dir,
        lbl_comp_dir_tarzst,
        lbl_open_app,
        lbl_archive_type,
        lbl_ext_here,
        lbl_ext_folder,
        lbl_inspect,
        lbl_sendto,
    ) = match lang {
        UiLang::Es => (
            "Comprimir con Rata — Zstd Turbo (.rtz)",
            "Comprimir con Rata — Zstd Ultra (.rtz)",
            "Comprimir con Rata — Rattle Verificado (.rtz)",
            "Comprimir carpeta con Rata — Zstd Turbo (.rtz)",
            "Comprimir carpeta con Rata — Universal (.tar.zst)",
            "Abrir Rata Compressor",
            "Archivo Comprimido Rata (.rtz)",
            "Extraer aquí con Rata",
            "Extraer en carpeta con Rata",
            "Inspeccionar en Rata Compressor",
            "Comprimir juntos con Rata (Zstd .rtz).lnk",
        ),
        UiLang::En => (
            "Compress with Rata — Zstd Turbo (.rtz)",
            "Compress with Rata — Zstd Ultra (.rtz)",
            "Compress with Rata — Rattle Verified (.rtz)",
            "Compress folder with Rata — Zstd Turbo (.rtz)",
            "Compress folder with Rata — Universal (.tar.zst)",
            "Open Rata Compressor",
            "Rata Compressed Archive (.rtz)",
            "Extract here with Rata",
            "Extract to folder with Rata",
            "Inspect in Rata Compressor",
            "Compress together with Rata (Zstd .rtz).lnk",
        ),
    };

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (classes, _) = hkcu
        .create_subkey(r"Software\Classes")
        .map_err(|e| format!("Failed opening HKCU\\Software\\Classes: {e}"))?;

    let not_archive_filter =
        "NOT System.FileExtension:=\".rtz\" AND NOT System.FileExtension:=\".zst\" AND NOT System.FileExtension:=\".tzst\"";

    // 1. File verbs: Zstd Turbo (Level 1 default), Zstd Ultra (Level 15), and Rattle Verified (Level 1)
    create_shell_verb(
        &classes,
        r"*\shell\RattleZip.Compress",
        lbl_comp_zstd,
        &icon_spec,
        &format!("\"{exe_str}\" --context-compress zstd 1 {lflag} \"%1\""),
        Some(not_archive_filter),
    )?;

    create_shell_verb(
        &classes,
        r"*\shell\RattleZip.CompressMax",
        lbl_comp_ultra,
        &icon_spec,
        &format!("\"{exe_str}\" --context-compress zstd 15 {lflag} \"%1\""),
        Some(not_archive_filter),
    )?;

    create_shell_verb(
        &classes,
        r"*\shell\RattleZip.CompressRattle",
        lbl_comp_rattle,
        &icon_spec,
        &format!("\"{exe_str}\" --context-compress rattle 1 {lflag} \"%1\""),
        Some(not_archive_filter),
    )?;

    // 2. Folder verbs: Zstd Turbo (.rtz) & Universal (.tar.zst)
    create_shell_verb(
        &classes,
        r"Directory\shell\RattleZip.CompressDir",
        lbl_comp_dir,
        &icon_spec,
        &format!("\"{exe_str}\" --context-compress zstd 1 {lflag} \"%1\""),
        None,
    )?;

    create_shell_verb(
        &classes,
        r"Directory\shell\RattleZip.CompressDirTarZst",
        lbl_comp_dir_tarzst,
        &icon_spec,
        &format!("\"{exe_str}\" --context-compress tarzst 3 {lflag} \"%1\""),
        None,
    )?;

    // 3. Desktop / Folder background verb
    create_shell_verb(
        &classes,
        r"Directory\Background\shell\RattleZip.Open",
        lbl_open_app,
        &icon_spec,
        &format!("\"{exe_str}\" {lflag} --workdir \"%V\""),
        None,
    )?;

    // 4. `.rtz` association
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

    // 5. Also add extraction options on `.zst`, `.tzst`, `.zz`, `.zlib`
    for zext in [
        r"SystemFileAssociations\.zst",
        r"SystemFileAssociations\.tzst",
        r"SystemFileAssociations\.zz",
        r"SystemFileAssociations\.zlib",
    ] {
        create_shell_verb(
            &classes,
            &format!(r"{zext}\shell\RattleZip.ExtractHere"),
            lbl_ext_here,
            &icon_spec,
            &format!("\"{exe_str}\" --context-extract-here {lflag} \"%1\""),
            None,
        )?;
        create_shell_verb(
            &classes,
            &format!(r"{zext}\shell\RattleZip.ExtractFolder"),
            lbl_ext_folder,
            &icon_spec,
            &format!("\"{exe_str}\" --context-extract-folder {lflag} \"%1\""),
            None,
        )?;
    }

    remove_sendto_shortcuts();
    let _ = create_sendto_shortcut(&exe_str, lbl_sendto, &lflag);

    notify_shell_associations_changed();
    Ok(())
}

pub fn uninstall_context_menu() -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(classes) =
        hkcu.open_subkey_with_flags(r"Software\Classes", winreg::enums::KEY_ALL_ACCESS)
    {
        let subkeys_to_remove = [
            r"*\shell\RattleZip.Compress",
            r"*\shell\RattleZip.CompressMax",
            r"*\shell\RattleZip.CompressRattle",
            r"Directory\shell\RattleZip.CompressDir",
            r"Directory\shell\RattleZip.CompressDirTarZst",
            r"Directory\Background\shell\RattleZip.Open",
            r"SystemFileAssociations\.rtz\shell\RattleZip.ExtractHere",
            r"SystemFileAssociations\.rtz\shell\RattleZip.ExtractFolder",
            r"SystemFileAssociations\.rtz\shell\open",
            r"SystemFileAssociations\.zst\shell\RattleZip.ExtractHere",
            r"SystemFileAssociations\.zst\shell\RattleZip.ExtractFolder",
            r"SystemFileAssociations\.tzst\shell\RattleZip.ExtractHere",
            r"SystemFileAssociations\.tzst\shell\RattleZip.ExtractFolder",
            r"SystemFileAssociations\.zz\shell\RattleZip.ExtractHere",
            r"SystemFileAssociations\.zz\shell\RattleZip.ExtractFolder",
            r"SystemFileAssociations\.zlib\shell\RattleZip.ExtractHere",
            r"SystemFileAssociations\.zlib\shell\RattleZip.ExtractFolder",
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
            "Comprimir juntos con Rata (Zstd .rtz).lnk",
            "Compress together with Rata (Zstd .rtz).lnk",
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
         $s.Arguments = '--context-compress zstd 1 {lflag}'; \
         $s.IconLocation = '{exe_escaped},0'; \
         $s.Save()"
    );
    let _ = Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_script])
        .status();
    Ok(())
}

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
