//! COM サーバー登録（`HKCR\CLSID\{...}\InprocServer32`）に書く値。レジストリ操作は TSF 層、値の組み立てはここ（H-124）。
//!
//! `ThreadingModel` は `Both`。`Apartment` だと、MTA のスレッドから `CoCreateInstance` する呼び出し元
//! （設定アプリ SystemSettings が「言語のオプション」で `ITfFnConfigure` を取りに来る経路）は別アパートメントの
//! プロキシを受け取り、標準のプロキシ・スタブを持たない `ITfFnConfigure` の QueryInterface が失敗して
//! 「オプション」が出ない可能性がある。`Both` なら呼び出し元のアパートメントにそのまま読み込まれる。
//! STA のスレッド（TSF のアプリ側）では従来と同じ挙動になる。

/// `InprocServer32` の `ThreadingModel`
pub const THREADING_MODEL: &str = "Both";

/// 32bit（WoW64 / `i686`）ホスト用 DLL のサブディレクトリ名。`x86\nagi_windows_tsf.dll` と置いてもよい
pub const X86_SUBDIR: &str = "x86";

/// DLL のパスから、`imserver.exe` / `nagi-settings.exe` / `nagi.ico` を置くインストール先を求める。
///
/// 通常（`nagi_windows_tsf.dll`・`nagi_windows_tsf_x86.dll` など）は DLL と同じディレクトリ。
/// 32bit 版を `x86` サブディレクトリに置いた場合（`<root>\x86\nagi_windows_tsf.dll`）は親の `<root>`。
/// 実行ファイルは 64bit 版を共用する（32bit ホストの DLL は同じ 64bit の imserver に接続するだけ）
pub fn install_root(dll_path: &std::path::Path) -> Option<std::path::PathBuf> {
    let dir = dll_path.parent()?;
    let in_x86 = dir
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(X86_SUBDIR));
    if in_x86 {
        // 親が無い（`x86/foo.dll` のような相対パス）ときは DLL のあるディレクトリのまま
        if let Some(root) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
            return Some(root.to_path_buf());
        }
    }
    Some(dir.to_path_buf())
}

/// `InprocServer32` キーに書く文字列値。`(値の名前, 値)`。名前 `None` は既定値
pub fn inproc_server_values(dll_path: &str) -> Vec<(Option<&'static str>, String)> {
    vec![
        (None, dll_path.to_owned()),
        (Some("ThreadingModel"), THREADING_MODEL.to_owned()),
    ]
}

/// DLL の文字列リソース ID: 入力方式の表示名（`build.rs` の STRINGTABLE と一致させる）
pub const STRING_ID_NAME: u32 = 101;

/// DLL の文字列リソース ID: 入力方式の説明（同上）
pub const STRING_ID_DESCRIPTION: u32 = 102;

/// 言語プロファイルのレジストリキー（`HKLM` 以下）。`RegisterProfile` が書く場所と同じ。
/// `clsid` / `profile` は `{XXXXXXXX-...}` 形式、`langid` は LANGID（日本語は `0x0411`）
pub fn language_profile_key(clsid: &str, langid: u16, profile: &str) -> String {
    format!(r"SOFTWARE\Microsoft\CTF\TIP\{clsid}\LanguageProfile\0x{langid:08x}\{profile}")
}

/// 言語プロファイルの `Display Description`（REG_EXPAND_SZ）の値。設定アプリが
/// `@<モジュール>,-<文字列 ID>` を MUI 形式で解決して表示名にする（Microsoft IME は
/// `@%SystemRoot%\system32\input.dll,-5183`）。`dll_path` は DLL の絶対パス
pub fn display_description_value(dll_path: &str) -> String {
    format!("@{dll_path},-{STRING_ID_NAME}")
}

/// `Display Description` を書いてよいか。`HKLM\SOFTWARE\Microsoft\CTF\TIP` は 32/64bit で共有され、
/// WoW64 上の 32bit DLL（`regsvr32` の x86 版）が既に入っている値（64bit DLL を指す）を
/// `…_x86.dll` で上書きすると、64bit の設定アプリが表示名を引けなくなる。WoW64 で既に値があれば書かない。
/// ネイティブ（32bit Windows・64bit）や、まだ値が無いときは書く
pub fn should_write_display_description(is_wow64: bool, existing: Option<&str>) -> bool {
    !(is_wow64 && existing.is_some_and(|v| !v.trim().is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_description_not_overwritten_under_wow64() {
        let v = r"@C:\Nagi\nagi_windows_tsf.dll,-101";
        assert!(!should_write_display_description(true, Some(v)));
        assert!(should_write_display_description(true, None));
        assert!(should_write_display_description(true, Some("  ")));
        assert!(should_write_display_description(false, Some(v)));
        assert!(should_write_display_description(false, None));
    }

    #[test]
    fn install_root_same_dir_for_normal_and_x86_suffixed_dll() {
        use std::path::{Path, PathBuf};
        for name in ["nagi_windows_tsf.dll", "nagi_windows_tsf_x86.dll"] {
            let p = Path::new("/pf/Nagi").join(name);
            assert_eq!(install_root(&p), Some(PathBuf::from("/pf/Nagi")));
        }
    }

    #[test]
    fn install_root_goes_up_from_x86_subdir() {
        use std::path::{Path, PathBuf};
        assert_eq!(
            install_root(Path::new("/pf/Nagi/x86/nagi_windows_tsf.dll")),
            Some(PathBuf::from("/pf/Nagi"))
        );
        assert_eq!(
            install_root(Path::new("/pf/Nagi/X86/nagi_windows_tsf.dll")),
            Some(PathBuf::from("/pf/Nagi"))
        );
        // x86 を含むだけの別名ディレクトリは対象外
        assert_eq!(
            install_root(Path::new("/pf/Nagi/x86-old/nagi_windows_tsf.dll")),
            Some(PathBuf::from("/pf/Nagi/x86-old"))
        );
        assert_eq!(
            install_root(Path::new("x86/nagi_windows_tsf.dll")),
            Some(PathBuf::from("x86"))
        );
        assert_eq!(install_root(Path::new("")), None);
    }

    #[test]
    fn inproc_server_uses_both_threading_model() {
        let v = inproc_server_values(r"C:\Program Files\Nagi\nagi_windows_tsf.dll");
        assert_eq!(
            v[0],
            (
                None,
                r"C:\Program Files\Nagi\nagi_windows_tsf.dll".to_owned()
            )
        );
        assert_eq!(v[1], (Some("ThreadingModel"), "Both".to_owned()));
    }

    #[test]
    fn language_profile_key_uses_eight_digit_hex_langid() {
        assert_eq!(
            language_profile_key("{AAAA}", 0x0411, "{BBBB}"),
            r"SOFTWARE\Microsoft\CTF\TIP\{AAAA}\LanguageProfile\0x00000411\{BBBB}"
        );
    }

    #[test]
    fn display_description_points_at_string_resource() {
        assert_eq!(
            display_description_value(r"C:\Program Files\Nagi\nagi_windows_tsf.dll"),
            r"@C:\Program Files\Nagi\nagi_windows_tsf.dll,-101"
        );
    }
}
