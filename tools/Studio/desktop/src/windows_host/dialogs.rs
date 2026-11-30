use super::wide;
use crate::session::{FileKind, FilePicker};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use webview2_com::CoTaskMemPWSTR;
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FileOpenDialog,
    FileSaveDialog, IFileDialog, SIGDN_FILESYSPATH,
};
use windows::core::{PCWSTR, PWSTR, Result, w};

const SOURCE: COMDLG_FILTERSPEC = COMDLG_FILTERSPEC {
    pszName: w!("ScriptSaber source"),
    pszSpec: w!("*.scriptsaber"),
};
const SESSION: COMDLG_FILTERSPEC = COMDLG_FILTERSPEC {
    pszName: w!("Studio session"),
    pszSpec: w!("*.toml"),
};

pub(super) struct WindowsPicker(pub(super) HWND);

impl FilePicker for WindowsPicker {
    fn open(&self) -> studio_engine::Result<Option<PathBuf>> {
        unsafe {
            let dialog: IFileDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST)?;
            dialog.SetFileTypes(&[
                COMDLG_FILTERSPEC {
                    pszName: w!("ScriptSaber files"),
                    pszSpec: w!("*.scriptsaber;*.toml"),
                },
                SOURCE,
                SESSION,
            ])?;
            Ok(self.select(&dialog)?)
        }
    }

    fn save(&self, suggested_name: &str, kind: FileKind) -> studio_engine::Result<Option<PathBuf>> {
        unsafe {
            let dialog: IFileDialog =
                CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetOptions(
                dialog.GetOptions()?
                    | FOS_FORCEFILESYSTEM
                    | FOS_PATHMUSTEXIST
                    | FOS_OVERWRITEPROMPT,
            )?;
            let filter = match kind {
                FileKind::Source => SOURCE,
                FileKind::Session => SESSION,
            };
            dialog.SetFileTypes(&[filter])?;
            let name = wide(suggested_name);
            let extension = wide(kind.extension());
            dialog.SetFileName(PCWSTR(name.as_ptr()))?;
            dialog.SetDefaultExtension(PCWSTR(extension.as_ptr()))?;
            Ok(self.select(&dialog)?)
        }
    }
}

impl WindowsPicker {
    fn select(&self, dialog: &IFileDialog) -> Result<Option<PathBuf>> {
        unsafe {
            match dialog.Show(Some(self.0)) {
                Ok(()) => {
                    let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
                    Ok(Some(native_path(path)))
                }
                Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => Ok(None),
                Err(error) => Err(error),
            }
        }
    }
}

pub(super) fn native_path(value: PWSTR) -> PathBuf {
    let value = CoTaskMemPWSTR::from(value);
    let reference = value.as_ref();
    let slice = unsafe { reference.as_pcwstr().as_wide() };
    PathBuf::from(OsString::from_wide(slice))
}
