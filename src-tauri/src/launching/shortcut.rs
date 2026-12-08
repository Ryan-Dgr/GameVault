use super::{LaunchError, validate_executable};
use std::{
    ffi::{OsStr, OsString},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf, Prefix},
};
use windows::{
    Win32::{
        Foundation::ERROR_CANCELLED,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
            CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, STGM_READ,
        },
        UI::Shell::{
            IShellLinkW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
            ShellLink,
        },
        UI::WindowsAndMessaging::SW_SHOWNORMAL,
    },
    core::{HRESULT, Interface, PCWSTR, w},
};

struct Apartment;

impl Apartment {
    fn new() -> windows::core::Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()? };
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

pub(super) struct Shortcut {
    executable: Vec<u16>,
    directory: Vec<u16>,
    arguments: Vec<u16>,
}

impl Shortcut {
    pub(super) fn load(path: &Path, executable: PathBuf) -> Result<Self, LaunchError> {
        let incomplete = |error| format!("Could not read the Windows shortcut: {error}");
        let path = path.canonicalize().map_err(|error| error.to_string())?;
        if !path.is_file()
            || !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
        {
            return Err("Choose an existing Windows .lnk shortcut.".into());
        }
        let path = shell_path(&path)?;
        let _apartment = Apartment::new().map_err(incomplete)?;
        let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }
            .map_err(incomplete)?;
        let file: IPersistFile = link.cast().map_err(incomplete)?;
        let mut target = vec![0; 32768];
        let mut directory = vec![0; 32768];
        let mut arguments = vec![0; 32768];
        unsafe {
            file.Load(PCWSTR(path.as_ptr()), STGM_READ)
                .map_err(incomplete)?;
            // Read the stored fields without asking Windows to search for a relocated target.
            link.GetPath(&mut target, std::ptr::null_mut(), 0)
                .map_err(incomplete)?;
            link.GetWorkingDirectory(&mut directory)
                .map_err(incomplete)?;
            link.GetArguments(&mut arguments).map_err(incomplete)?;
        }
        trim_field(&mut target)?;
        trim_field(&mut directory)?;
        trim_field(&mut arguments)?;
        let target =
            String::from_utf16(&target[..target.len() - 1]).map_err(|error| error.to_string())?;
        if validate_executable(&target).ok().as_ref() != Some(&executable) {
            return Err(
                "This shortcut must point directly to the executable saved for this local entry."
                    .into(),
            );
        }
        let directory = if directory.len() == 1 {
            executable
                .parent()
                .ok_or("Executable has no parent directory.")?
                .to_owned()
        } else {
            let directory = PathBuf::from(OsString::from_wide(&directory[..directory.len() - 1]));
            if !directory.is_absolute() || !directory.is_dir() {
                return Err(
                    "The shortcut's Start in folder must be an existing absolute directory.".into(),
                );
            }
            directory
                .canonicalize()
                .map_err(|error| error.to_string())?
        };
        Ok(Self {
            executable: shell_path(&executable)?,
            directory: shell_path(&directory)?,
            arguments,
        })
    }

    pub(super) fn launch(self, window: &tauri::WebviewWindow) -> Result<(), LaunchError> {
        let _apartment = Apartment::new().map_err(|error| error.to_string())?;
        let owner = window.hwnd().map_err(|error| error.to_string())?;
        let mut request = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            hwnd: owner,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(self.executable.as_ptr()),
            // Pass the link's Windows command line verbatim as the argument field.
            lpParameters: PCWSTR(self.arguments.as_ptr()),
            lpDirectory: PCWSTR(self.directory.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        unsafe { ShellExecuteExW(&mut request) }.map_err(shell_error)
    }
}

fn shell_error(error: windows::core::Error) -> LaunchError {
    if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
        LaunchError::Cancelled
    } else {
        format!("Windows could not launch the shortcut: {error}").into()
    }
}

fn trim_field(value: &mut Vec<u16>) -> Result<(), LaunchError> {
    let end = value
        .iter()
        .position(|character| *character == 0)
        .filter(|end| *end < value.len() - 1)
        .ok_or("The shortcut contains a field that is too long.")?;
    value.truncate(end + 1);
    Ok(())
}

fn shell_path(path: &Path) -> Result<Vec<u16>, LaunchError> {
    if !matches!(path.components().next(), Some(std::path::Component::Prefix(prefix))
        if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
    {
        return Err("Choose a shortcut, executable and Start in folder on a local drive.".into());
    }
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    let prefix: Vec<u16> = OsStr::new(r"\\?\").encode_wide().collect();
    Ok(wide
        .strip_prefix(prefix.as_slice())
        .unwrap_or(&wide)
        .iter()
        .copied()
        .chain([0])
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_shortcut_fields_without_launching_and_rejects_another_target() {
        let profile = tempfile::tempdir().unwrap();
        let executable = std::env::current_exe().unwrap().canonicalize().unwrap();
        let work = profile.path().join("Start in folder");
        std::fs::create_dir(&work).unwrap();
        let shortcut = profile.path().join("Test shortcut.lnk");
        let arguments = w!(r#"--label "Test profile" --empty """#);
        {
            let _apartment = Apartment::new().unwrap();
            let link: IShellLinkW =
                unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }.unwrap();
            let file: IPersistFile = link.cast().unwrap();
            unsafe {
                link.SetPath(PCWSTR(shell_path(&executable).unwrap().as_ptr()))
                    .unwrap();
                link.SetWorkingDirectory(PCWSTR(shell_path(&work).unwrap().as_ptr()))
                    .unwrap();
                link.SetArguments(arguments).unwrap();
                file.Save(PCWSTR(shell_path(&shortcut).unwrap().as_ptr()), true)
                    .unwrap();
            }
        }
        let loaded = Shortcut::load(&shortcut, executable).unwrap();
        assert_eq!(
            loaded.arguments,
            unsafe { arguments.as_wide() }
                .iter()
                .copied()
                .chain([0])
                .collect::<Vec<_>>()
        );
        assert_eq!(
            loaded.directory,
            shell_path(&work.canonicalize().unwrap()).unwrap()
        );

        let other = profile.path().join("other.exe");
        std::fs::write(&other, []).unwrap();
        assert!(matches!(
            Shortcut::load(&shortcut, other.canonicalize().unwrap()),
            Err(LaunchError::Failed(_))
        ));
    }

    #[test]
    fn windows_consent_cancellation_is_distinct_from_a_launch_error() {
        assert!(matches!(
            shell_error(HRESULT::from_win32(ERROR_CANCELLED.0).into()),
            LaunchError::Cancelled
        ));
        assert!(matches!(
            shell_error(HRESULT::from_win32(5).into()),
            LaunchError::Failed(_)
        ));
    }
}
