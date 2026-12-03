//! Authenticates messages from HTML created by the native browser.

use std::fmt::Write;
use windows_sys::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};

pub fn nonce() -> Option<String> {
    let mut bytes = [0u8; 16];
    let status = unsafe {
        BCryptGenRandom(std::ptr::null_mut(), bytes.as_mut_ptr(), bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG)
    };
    if status != 0 {
        return None;
    }
    let mut value = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut value, "{byte:02x}").expect("writing to a String cannot fail");
    }
    Some(value)
}

pub fn equip(html: &str, nonce: &str) -> String {
    const SCRIPT: &str = r#"<script>
    (() => {
      const token = '__TOKEN__';
      window.__kittenPost = message => window.chrome.webview.postMessage({...message, token});
      document.addEventListener('click', event => {
        const link = event.target.closest?.('a[href]');
        if (!link || link.protocol.toLowerCase() !== 'kitten:') return;
        event.preventDefault();
        if (event.isTrusted) window.__kittenPost({cmd:'internal', url:link.href});
      }, true);
    })();
    </script>"#;
    let script = SCRIPT.replace("__TOKEN__", nonce);
    // Built-in pages differ in their head markup. Insert the bootstrap just
    // before the closing head when present and before page markup otherwise.
    if let Some(position) = html.find("</head>") {
        let mut output = html.to_owned();
        output.insert_str(position, &script);
        output
    } else if let Some(rest) = html.strip_prefix("<!doctype html>") {
        format!("<!doctype html>{script}{rest}")
    } else {
        format!("{script}{html}")
    }
}

pub fn accepts(expected: Option<&str>, source: &str, supplied: Option<&str>) -> bool {
    source == "about:blank" && expected.is_some() && expected == supplied
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_messages_require_the_current_token_and_document_source() {
        assert!(accepts(Some("current"), "about:blank", Some("current")));
        assert!(!accepts(None, "about:blank", None));
        assert!(!accepts(Some("current"), "about:blank", Some("previous")));
        assert!(!accepts(Some("current"), "https://example.org/", Some("current")));
    }
}
