//! The only code of ours that goes online: to github.com, and to the one place where GitHub keeps the files of releases.

use skimview_core::{PRODUCT, Version, version};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows::Win32::Networking::WinHttp::*;
use windows::core::{HSTRING, PCWSTR, w};

pub const REPOSITORY: &str = "dukesmith0/skimviewer";
pub const SUMS: &str = "SHA256SUMS.txt";
/// Made on the owner's PC by `just publish`.
pub const SIGNATURE: &str = "SHA256SUMS.txt.sig";
/// The installer has about 20 MB.
pub const LARGEST: usize = 200 << 20;
/// For one file. A connection that stands still ends after 30 seconds.
const LONGEST: Duration = Duration::from_secs(10 * 60);

/// Sends one request and waits for the answer. Links in it are not followed. GitHub gets our name and what every web server
/// sees, but no cookies and no sign-in, which Windows would otherwise add.
fn request(verb: PCWSTR, server: &str, page: &str) -> windows::core::Result<*mut c_void> {
    let without = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
    // SAFETY: the texts and numbers outlive the calls. If one handle is missing, the next call only fails. There are never
    // more than a few, and Windows closes them when this program ends.
    unsafe {
        let session = WinHttpOpen(&HSTRING::from(PRODUCT), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0);
        WinHttpSetTimeouts(session, 10_000, 10_000, 30_000, 30_000)?;
        let connection = WinHttpConnect(session, &HSTRING::from(server), INTERNET_DEFAULT_HTTPS_PORT, 0);
        let request = WinHttpOpenRequest(connection, verb, &HSTRING::from(page), None, None, null(), WINHTTP_FLAG_SECURE);
        WinHttpSetOption(Some(request), WINHTTP_OPTION_DISABLE_FEATURE, Some(&without.to_ne_bytes()))?;
        WinHttpSendRequest(request, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request, null_mut())?;
        Ok(request)
    }
}

/// One line of an answer.
fn header(request: *mut c_void, which: u32) -> windows::core::Result<String> {
    let mut text = [0u16; 4096]; // the links to files have about 900 letters
    let mut bytes = size_of_val(&text) as u32;
    // SAFETY: there is room for as many bytes as it says.
    unsafe { WinHttpQueryHeaders(request, which, None, Some(text.as_mut_ptr().cast()), &mut bytes, null_mut()) }?;
    Ok(String::from_utf16_lossy(&text[..bytes as usize / 2]))
}

/// GitHub answers with a link to the newest release. Drafts and prereleases do not count for it.
pub fn newest(repository: &str) -> Result<Option<Version>, String> {
    let link = request(w!("HEAD"), "github.com", &format!("/{repository}/releases/latest")).and_then(|answer| header(answer, WINHTTP_QUERY_LOCATION));
    found(&link.map_err(|e| format!("GitHub does not say what is newest: {e}"))?, repository)
}

/// Without a release, the link leads to the list of them.
fn found(link: &str, repository: &str) -> Result<Option<Version>, String> {
    let list = format!("https://github.com/{repository}/releases");
    if link == list {
        return Ok(None);
    }
    let tag = link.strip_prefix(&format!("{list}/tag/v")).and_then(version);
    tag.map(Some).ok_or("GitHub's answer is not a version".into())
}

/// A file of a release, no larger than this.
pub fn download(repository: &str, new: Version, file: &str, most: usize) -> Result<Vec<u8>, String> {
    let [a, b, c] = new;
    let failed = |e: windows::core::Error| format!("{file} cannot be downloaded: {e}");
    let mut answer = request(w!("GET"), "github.com", &format!("/{repository}/releases/download/v{a}.{b}.{c}/{file}")).map_err(failed)?;
    if header(answer, WINHTTP_QUERY_STATUS_CODE).map_err(failed)? == "302" {
        let link = header(answer, WINHTTP_QUERY_LOCATION).map_err(failed)?;
        let page = stored(&link).ok_or(format!("GitHub sends us somewhere else for {file}"))?;
        answer = request(w!("GET"), STORE, page).map_err(failed)?;
    }
    let status = header(answer, WINHTTP_QUERY_STATUS_CODE).map_err(failed)?;
    if status != "200" {
        return Err(format!("GitHub answers {status} for {file}"));
    }
    let (began, mut bytes, mut part) = (Instant::now(), Vec::new(), vec![0u8; 1 << 16]);
    loop {
        let mut read = 0;
        // SAFETY: there is room for as many bytes as it says.
        unsafe { WinHttpReadData(answer, part.as_mut_ptr().cast(), part.len() as u32, &mut read) }.map_err(failed)?;
        if read == 0 {
            return Ok(bytes);
        }
        bytes.extend_from_slice(&part[..read as usize]);
        if bytes.len() > most {
            return Err(format!("{file} is larger than it can be"));
        }
        if began.elapsed() > LONGEST {
            return Err(format!("{file} takes too long"));
        }
    }
}

/// "Needed for downloading release assets", says GitHub: docs.github.com/actions/reference/runners/self-hosted-runners
const STORE: &str = "release-assets.githubusercontent.com";

/// The page that a link leads to, if it is in the one place where the files are, over HTTPS.
fn stored(link: &str) -> Option<&str> {
    link.strip_prefix("https://")?.strip_prefix(STORE).filter(|page| page.starts_with('/'))
}

/// What the list says about this file, in small letters.
pub fn sum(list: &[u8], file: &str) -> Option<String> {
    let list = std::str::from_utf8(list).ok()?;
    let (sum, _) = list.lines().filter_map(|line| line.split_once("  ")).find(|(_, name)| *name == file)?;
    (sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit())).then(|| sum.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::{Installer, sha256};
    use crate::signature::{KEYS, signed_sum};

    #[test]
    #[ignore = "asks GitHub, and downloads 40 MB"]
    fn github_has_a_newest_version_and_its_files() {
        let new = newest(REPOSITORY).unwrap().unwrap();
        assert!(new >= [0, 1, 0], "{new:?}");
        let get = |file: &str, most| download(REPOSITORY, new, file, most);
        let (list, signature) = (get(SUMS, 1 << 16).unwrap(), get(SIGNATURE, 1 << 10).unwrap());
        for installer in [Installer::Exe, Installer::Msi] {
            assert_eq!(sha256(&get(installer.file(), LARGEST).unwrap()), signed_sum(&KEYS, &list, installer.file(), new, &signature).unwrap());
        }
        assert!(get(Installer::Msi.file(), 1 << 20).unwrap_err().contains("larger"));
        assert!(get("there is no such file", 1 << 20).unwrap_err().contains("404"));
    }

    #[test]
    fn nothing_but_the_page_of_a_plain_version_counts() {
        let found = |link: &str| found(link, "some/thing");
        assert_eq!(found("https://github.com/some/thing/releases/tag/v0.10.0"), Ok(Some([0, 10, 0])));
        assert_eq!(found("https://github.com/some/thing/releases"), Ok(None), "nothing is published");
        for bad in [
            "", "/", "0.2.0", "https://github.com/some/thing", "https://github.com/some/thing/releases/", "https://github.com/some/thing/releases/tag/", "https://github.com/some/thing/releases/tag/v",
            "https://github.com/some/thing/releases/tag/1.2.3", // the installer is looked for under a tag with a v
            "https://github.com/some/thing/releases/tag/v01.2.3", // and this one would be under v1.2.3
            "https://github.com/some/thing/releases/tag/v1.2.3-beta.1", "https://github.com/some/thing/releases/tag/vv1.2.3", "https://github.com/some/thing/releases/tag/v1.2.3/", "https://github.com/some/thing/releases/tag/v1.2.3?a=1",
            "https://github.com/some/thing/releases/tag/v1.2.3\n", "https://github.com/some/thing/releases/tag/../../v1.2.3", "https://github.com/some/thing/releases/latest", "https://github.com/another/thing/releases/tag/v1.2.3",
            "http://github.com/some/thing/releases/tag/v1.2.3", "https://github.com.example.org/some/thing/releases/tag/v1.2.3", "https://github.com/login?return_to=/some/thing/releases/tag/v1.2.3",
        ] {
            assert!(found(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_download_goes_nowhere_but_to_where_github_keeps_its_files() {
        assert_eq!(stored("https://release-assets.githubusercontent.com/a/b?c=d%2Fe&f=https://example.org"), Some("/a/b?c=d%2Fe&f=https://example.org"));
        for bad in [
            "", "/a/b", "http://release-assets.githubusercontent.com/a", "HTTP://release-assets.githubusercontent.com/a", "ftp://release-assets.githubusercontent.com/a", "//release-assets.githubusercontent.com/a",
            "https://release-assets.githubusercontent.com", "https://release-assets.githubusercontent.com:444/a", "https://release-assets.githubusercontent.com.example.org/a", "https://release-assets.githubusercontent.com@example.org/a",
            "https://user@release-assets.githubusercontent.com/a", "https://example.org/https://release-assets.githubusercontent.com/a", "https://example.org/a", "https://raw.githubusercontent.com/a", "https://github.com/some/thing",
        ] {
            assert_eq!(stored(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_sum_is_the_one_of_that_very_file() {
        let [first, second] = ["0123456789abcdef".repeat(4), "FEDCBA9876543210".repeat(4)];
        let list = format!("{first}  SkimViewer-setup.exe\n{second}  SkimViewer.msi\nabc  short.txt\n{}  no hex.txt\n", "g".repeat(64));
        assert_eq!(sum(list.as_bytes(), "SkimViewer-setup.exe"), Some(first));
        assert_eq!(sum(list.replace('\n', "\r\n").as_bytes(), "SkimViewer.msi"), Some(second.to_lowercase()));
        for missing in ["", "SkimViewer", "skimviewer.msi", "Viewer.msi", "short.txt", "no hex.txt"] {
            assert_eq!(sum(list.as_bytes(), missing), None, "{missing}");
        }
        assert_eq!(sum(&[0xff, 0xfe, 0], "SkimViewer.msi"), None);
    }
}
