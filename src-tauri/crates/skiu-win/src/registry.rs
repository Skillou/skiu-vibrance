//! Lecture du registre Windows (lanceurs installes).

use windows_sys::Win32::{
    Foundation::ERROR_SUCCESS,
    System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER,
        HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ,
    },
};

#[derive(Debug, Clone, Copy)]
pub enum Root {
    User,
    Machine,
}

impl Root {
    fn key(self) -> HKEY {
        match self {
            Root::User => HKEY_CURRENT_USER,
            Root::Machine => HKEY_LOCAL_MACHINE,
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Texte de la valeur `name`, ou `None` si elle est absente ou vide.
pub fn text(root: Root, path: &str, name: &str) -> Option<String> {
    let (path, name) = (wide(path), wide(name));
    let mut buf = [0u16; 1024];
    let mut size = core::mem::size_of_val(&buf) as u32;
    // Accepte aussi REG_EXPAND_SZ, dont les variables sont alors remplacees.
    let status = unsafe {
        RegGetValueW(
            root.key(),
            path.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            core::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end])).filter(|s| !s.trim().is_empty())
}

/// Noms des sous-cles, ou `None` si la cle n'existe pas.
pub fn subkeys(root: Root, path: &str) -> Option<Vec<String>> {
    let path = wide(path);
    let mut key: HKEY = core::ptr::null_mut();
    let mut out = Vec::new();
    unsafe {
        if RegOpenKeyExW(root.key(), path.as_ptr(), 0, KEY_READ, &mut key) != ERROR_SUCCESS {
            return None;
        }
        for i in 0.. {
            let mut buf = [0u16; 256];
            let mut len = buf.len() as u32;
            let status = RegEnumKeyExW(
                key,
                i,
                buf.as_mut_ptr(),
                &mut len,
                core::ptr::null(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
            );
            if status != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
        }
        RegCloseKey(key);
    }
    Some(out)
}
