use std::io;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW,
    RegQueryInfoKeyW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE,
    KEY_SET_VALUE, REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE, REG_SAM_FLAGS, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};

use super::{Registry, Value};

/// The keys of the user who runs the program, `HKEY_CURRENT_USER`.
pub struct CurrentUser {
    root: String,
}

impl CurrentUser {
    pub fn here() -> CurrentUser {
        CurrentUser::below("")
    }

    /// All keys are inside `root`, which tests use to stay away from the real ones.
    pub(super) fn below(root: &str) -> CurrentUser {
        CurrentUser { root: root.into() }
    }

    fn path(&self, key: &str) -> Vec<u16> {
        match self.root.is_empty() {
            true => wide(key),
            false => wide(&format!(r"{}\{key}", self.root)),
        }
    }

    fn open(&self, key: &str, rights: REG_SAM_FLAGS) -> Opened {
        let path = self.path(key);
        let mut handle = HKEY::default();
        // SAFETY: the path ends with a zero, and `handle` takes the key.
        let done = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(path.as_ptr()),
                None,
                rights,
                &mut handle,
            )
        };
        match done {
            ERROR_SUCCESS => Opened::Key(Key(handle)),
            ERROR_FILE_NOT_FOUND => Opened::None,
            error => Opened::Failed(failed(error)),
        }
    }
}

enum Opened {
    Key(Key),
    None,
    Failed(io::Error),
}

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the key was opened here and is closed once.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn failed(error: WIN32_ERROR) -> io::Error {
    io::Error::from_raw_os_error(error.0 as i32)
}

fn done(error: WIN32_ERROR) -> io::Result<()> {
    match error {
        ERROR_SUCCESS => Ok(()),
        error => Err(failed(error)),
    }
}

/// That there was nothing to delete is no trouble.
fn gone(error: WIN32_ERROR) -> io::Result<()> {
    match error {
        ERROR_FILE_NOT_FOUND => Ok(()),
        error => done(error),
    }
}

impl Registry for CurrentUser {
    fn changed(&self) {
        // Keys of a test are none of the system.
        if self.root.is_empty() {
            // SAFETY: this event takes no items.
            unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
        }
    }

    fn read(&self, key: &str, name: &str) -> io::Result<Option<Value>> {
        let key = match self.open(key, KEY_QUERY_VALUE) {
            Opened::Key(key) => key,
            Opened::None => return Ok(None),
            Opened::Failed(error) => return Err(error),
        };
        let name = wide(name);
        let (mut kind, mut size) = (REG_VALUE_TYPE::default(), 0u32);
        // SAFETY: without a buffer this only says the size of the value.
        let found = unsafe {
            RegQueryValueExW(
                key.0,
                PCWSTR(name.as_ptr()),
                None,
                Some(&mut kind),
                None,
                Some(&mut size),
            )
        };
        if found == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        done(found)?;
        if kind != REG_SZ && kind != REG_EXPAND_SZ {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut bytes = vec![0u8; size as usize];
        // SAFETY: the buffer is as long as `size` says.
        done(unsafe {
            RegQueryValueExW(
                key.0,
                PCWSTR(name.as_ptr()),
                None,
                None,
                Some(bytes.as_mut_ptr()),
                Some(&mut size),
            )
        })?;
        bytes.truncate(size as usize);
        let (units, _) = bytes.as_chunks::<2>();
        let units: Vec<u16> = units.iter().map(|b| u16::from_le_bytes(*b)).collect();
        let text = units.split(|unit| *unit == 0).next().unwrap_or_default();
        Ok(Some(Value {
            text: String::from_utf16_lossy(text),
            expands: kind == REG_EXPAND_SZ,
        }))
    }

    fn write(&self, key: &str, name: &str, value: &Value) -> io::Result<()> {
        let path = self.path(key);
        let mut handle = HKEY::default();
        // SAFETY: the path ends with a zero, and `handle` takes the key.
        done(unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(path.as_ptr()),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut handle,
                None,
            )
        })?;
        let key = Key(handle);
        let name = wide(name);
        let text = wide(&value.text);
        let bytes: Vec<u8> = text.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        let kind = if value.expands { REG_EXPAND_SZ } else { REG_SZ };
        // SAFETY: the name ends with a zero, and the bytes are those of the slice.
        done(unsafe { RegSetValueExW(key.0, PCWSTR(name.as_ptr()), None, kind, Some(&bytes)) })
    }

    fn delete_value(&self, key: &str, name: &str) -> io::Result<()> {
        let key = match self.open(key, KEY_SET_VALUE) {
            Opened::Key(key) => key,
            Opened::None => return Ok(()),
            Opened::Failed(error) => return Err(error),
        };
        let name = wide(name);
        // SAFETY: the name ends with a zero.
        gone(unsafe { RegDeleteValueW(key.0, PCWSTR(name.as_ptr())) })
    }

    fn delete_tree(&self, key: &str) -> io::Result<()> {
        let path = self.path(key);
        // SAFETY: the path ends with a zero.
        gone(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr())) })?;
        // SAFETY: as above. This takes the emptied key itself, if it is still there.
        gone(unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr())) })
    }

    fn delete_if_empty(&self, key: &str) -> io::Result<()> {
        let open = match self.open(key, KEY_QUERY_VALUE) {
            Opened::Key(open) => open,
            Opened::None => return Ok(()),
            Opened::Failed(error) => return Err(error),
        };
        let (mut keys, mut values) = (0u32, 0u32);
        // SAFETY: only the two counts are asked for.
        done(unsafe {
            RegQueryInfoKeyW(
                open.0,
                None,
                None,
                None,
                Some(&mut keys),
                None,
                None,
                Some(&mut values),
                None,
                None,
                None,
                None,
            )
        })?;
        drop(open);
        if keys > 0 || values > 0 {
            return Ok(());
        }
        let path = self.path(key);
        // SAFETY: the path ends with a zero.
        let deleted = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr())) };
        match deleted {
            // A key that got a key below it in between stays. A value written in between
            // goes with the key, as Windows has no call that deletes only an empty one.
            ERROR_ACCESS_DENIED => Ok(()),
            error => gone(error),
        }
    }
}
