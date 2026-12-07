/// Returns true when release `latest` (e.g. "v3.2.0" or "3.2.0") is newer than `current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    let parts = |v: &str| -> Vec<u32> {
        v.strip_prefix('v')
            .unwrap_or(v)
            .split('.')
            .map(|n| n.parse::<u32>().unwrap_or(0))
            .collect()
    };
    let a = parts(latest);
    let b = parts(current);
    let len = a.len().max(b.len());
    for i in 0..len {
        let av = *a.get(i).unwrap_or(&0);
        let bv = *b.get(i).unwrap_or(&0);
        if av != bv {
            return av > bv;
        }
    }
    false
}

/// Checks GitHub Releases once via WinHTTP and returns the newer version tag (without `v`), if any.
#[cfg(windows)]
pub fn fetch_latest_update(current_version: &str) -> Option<String> {
    use serde::Deserialize;
    use std::ffi::c_void;
    use windows::Win32::Networking::WinHttp::*;
    use windows::core::{HSTRING, PCWSTR};

    #[derive(Deserialize)]
    struct Release {
        tag_name: Option<String>,
    }

    unsafe {
        let agent = HSTRING::from(format!("HafaClip/{current_version}"));
        let session = WinHttpOpen(
            &agent,
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return None;
        }
        struct Handle(*mut c_void);
        impl Drop for Handle {
            fn drop(&mut self) {
                if !self.0.is_null() {
                    unsafe {
                        let _ = WinHttpCloseHandle(self.0);
                    }
                }
            }
        }
        let _session = Handle(session);
        let host = HSTRING::from("api.github.com");
        let conn = WinHttpConnect(session, &host, 443, 0);
        if conn.is_null() {
            return None;
        }
        let _conn = Handle(conn);
        let verb = HSTRING::from("GET");
        let path = HSTRING::from("/repos/alimwork85-web/hafaclip/releases/latest");
        let req = WinHttpOpenRequest(
            conn,
            &verb,
            &path,
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if req.is_null() {
            return None;
        }
        let _req = Handle(req);
        let headers: Vec<u16> = "Accept: application/vnd.github+json\r\n"
            .encode_utf16()
            .collect();
        let _ = WinHttpAddRequestHeaders(
            req,
            &headers,
            WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
        );
        if WinHttpSendRequest(req, None, None, 0, 0, 0).is_err() {
            return None;
        }
        if WinHttpReceiveResponse(req, std::ptr::null_mut()).is_err() {
            return None;
        }

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .is_err()
            || status != 200
        {
            return None;
        }

        let mut body = Vec::new();
        loop {
            let mut avail = 0u32;
            if WinHttpQueryDataAvailable(req, &mut avail).is_err() || avail == 0 {
                break;
            }
            let mut buf = vec![0u8; avail as usize];
            let mut read = 0u32;
            if WinHttpReadData(req, buf.as_mut_ptr() as *mut c_void, avail, &mut read).is_err()
                || read == 0
            {
                break;
            }
            body.extend_from_slice(&buf[..read as usize]);
            if body.len() > 256 * 1024 {
                break;
            }
        }

        let release: Release = serde_json::from_slice(&body).ok()?;
        let tag = release.tag_name?;
        if is_newer(&tag, current_version) {
            Some(tag.strip_prefix('v').unwrap_or(&tag).to_string())
        } else {
            None
        }
    }
}

#[cfg(not(windows))]
pub fn fetch_latest_update(_current_version: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_comparison() {
        assert!(is_newer("v3.1.0", "3.0.2"));
        assert!(is_newer("4.0.0", "3.9.9"));
        assert!(is_newer("v3.0.10", "3.0.9"));
        assert!(!is_newer("v3.1.0", "3.1.0"));
        assert!(!is_newer("3.0.2", "3.1.0"));
        assert!(!is_newer("v3.1", "3.1.0"));
    }
}
