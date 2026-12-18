use crate::diagnostics::{Event as Diagnostic, record};
use base64::{Engine, engine::general_purpose::STANDARD};
use crabtime_ui::updates::{
    ApplyUpdate, CURRENT_REVISION, MAX_FEED_BYTES, Package, Release, ReleaseEnvelope, UpdateBackend,
};
use gpui::{App, Task};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Write},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    ptr,
};
use url::{Host, Url};
use windows_sys::Win32::{
    Security::{
        Cryptography::{
            CERT_CONTEXT, CERT_STORE_OPEN_EXISTING_FLAG, CERT_STORE_PROV_SYSTEM_W,
            CERT_STORE_READONLY_FLAG, CERT_SYSTEM_STORE_LOCAL_MACHINE, CRYPT_VERIFY_MESSAGE_PARA,
            CertCloseStore, CertEnumCertificatesInStore, CertFreeCertificateContext, CertOpenStore,
            CryptVerifyDetachedMessageSignature, PKCS_7_ASN_ENCODING, X509_ASN_ENCODING,
        },
        WinTrust::{
            WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
            WTD_CHOICE_FILE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
            WinVerifyTrustEx,
        },
    },
    System::SystemInformation::GetSystemDirectoryW,
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};

const RELEASE_ORIGIN: Option<&str> = option_env!("CRABTIME_RELEASE_ORIGIN");
const SIGNER_SHA256: Option<&str> = option_env!("CRABTIME_RELEASE_SIGNER_SHA256");

pub(crate) fn backend(setup: bool) -> Option<UpdateBackend> {
    let current = CURRENT_REVISION.and_then(|revision| revision.parse().ok());
    if !setup && (current.is_none() || RELEASE_ORIGIN.is_none() || SIGNER_SHA256.is_none()) {
        return None;
    }
    Some(UpdateBackend {
        current: current.unwrap_or(0),
        check,
        stage,
        windows: true,
    })
}

fn origin() -> Result<Url, String> {
    let address = RELEASE_ORIGIN.ok_or("This build has no update server configured.")?;
    release_origin(address).ok_or_else(|| {
        "The update server must use HTTPS (or loopback HTTP for development).".into()
    })
}

fn release_origin(address: &str) -> Option<Url> {
    let mut url = Url::parse(address).ok()?;
    let loopback = match url.host()? {
        Host::Domain(host) => host == "localhost",
        Host::Ipv4(ip) => ip.is_loopback(),
        Host::Ipv6(ip) => ip.is_loopback(),
    };
    if (url.scheme() != "https" && !(url.scheme() == "http" && loopback))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    if !url.path().ends_with('/') {
        url.set_path(&format!("{}/", url.path()));
    }
    Some(url)
}

fn check(cx: &mut App) -> Task<Result<Option<Release>, String>> {
    cx.background_executor().spawn(async {
        let mut bytes = Vec::new();
        curl_to(
            &origin()?
                .join("release.json")
                .map_err(|_| "Invalid release feed URL.")?,
            &mut bytes,
            MAX_FEED_BYTES,
        )?;
        let release = verify_release(&bytes, SIGNER_SHA256.unwrap_or_default())?;
        if release_origin(&release.site).as_ref() != Some(&origin()?) {
            return Err("The signed release is for a different update channel.".into());
        }
        Ok(release.windows_x64.is_some().then_some(release))
    })
}

fn verify_release(bytes: &[u8], pin: &str) -> Result<Release, String> {
    if pin.len() != 64 || !pin.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("This build has no valid release signing certificate pin.".into());
    }
    let envelope = ReleaseEnvelope::parse(bytes)?;
    let signature = STANDARD
        .decode(envelope.signature)
        .map_err(|_| "Invalid release signature.")?;
    let message = envelope.manifest.as_bytes();
    let params = CRYPT_VERIFY_MESSAGE_PARA {
        cbSize: size_of::<CRYPT_VERIFY_MESSAGE_PARA>() as u32,
        dwMsgAndCertEncodingType: X509_ASN_ENCODING | PKCS_7_ASN_ENCODING,
        ..Default::default()
    };
    let mut signer: *mut CERT_CONTEXT = ptr::null_mut();
    // Windows verifies the detached CMS signature over the exact manifest bytes.
    // The returned certificate is then pinned instead of trusting any system CA.
    let ok = unsafe {
        CryptVerifyDetachedMessageSignature(
            &params,
            0,
            signature.as_ptr(),
            signature.len() as u32,
            1,
            &message.as_ptr(),
            &(message.len() as u32),
            &mut signer,
        )
    };
    if signer.is_null() {
        return Err("Release signature did not verify.".into());
    }
    let actual = unsafe {
        let bytes =
            std::slice::from_raw_parts((*signer).pbCertEncoded, (*signer).cbCertEncoded as usize);
        let digest = Sha256::digest(bytes);
        CertFreeCertificateContext(signer);
        digest
    };
    if ok == 0 || !digest_hex(&actual).eq_ignore_ascii_case(pin) {
        return Err("Release was not signed by this CrabTime channel.".into());
    }
    Release::parse(&envelope.manifest)
}

fn stage(release: Release, cx: &mut App) -> Task<Result<ApplyUpdate, String>> {
    cx.background_executor().spawn(async move {
        let revision = release.revision;
        record(Diagnostic::DownloadingUpdate { revision });
        let result = stage_package(release);
        if result.is_err() {
            record(Diagnostic::UpdateStagingFailed { revision });
        }
        result
    })
}

fn stage_package(release: Release) -> Result<ApplyUpdate, String> {
    let revision = release.revision;
    let package = release
        .windows_x64
        .as_ref()
        .ok_or("This release has no Windows package.")?;
    let url = origin()?
        .join(&release.windows_path())
        .map_err(|_| "Invalid package URL.")?;
    let directory = tempfile::Builder::new()
        .prefix("crabtime-update-")
        .tempdir()
        .map_err(|_| "Could not create a staging directory.")?;
    let path = directory.path().join("CrabTime.msix");
    let mut file = File::create(&path).map_err(|_| "Could not stage the update package.")?;
    let (length, digest) = curl_to(&url, &mut file, package.bytes)?;
    ensure_package(package, length, digest)?;
    record(Diagnostic::UpdateBytesVerified { revision });
    file.sync_all()
        .map_err(|_| "Could not finish staging the package.")?;
    drop(file);
    preflight_windows_trust(&path)?;
    record(Diagnostic::UpdateReady { revision });
    Ok(Box::new(move |cx| {
        cx.background_executor().spawn(async move {
            record(Diagnostic::OpeningInstaller { revision });
            // ShellExecute may dispatch Windows messages while it waits
            // for the handler. Never call it from a GPUI window callback.
            open_package(&path)?;
            // App Installer can open the file after ShellExecute returns.
            let _ = directory.keep();
            record(Diagnostic::InstallerOpened { revision });
            Ok(())
        })
    }))
}

fn preflight_windows_trust(path: &Path) -> Result<(), String> {
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: wide.as_ptr(),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        ..Default::default()
    };
    let status = unsafe { WinVerifyTrustEx(ptr::null_mut(), &mut action, &mut data) } as u32;
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    unsafe { WinVerifyTrustEx(ptr::null_mut(), &mut action, &mut data) };
    let result = match status {
        0 => Ok(()),
        0x800B0109 | 0x800B010A => {
            // Some Authenticode policies require a CA chain. MSIX also
            // supports an exact publisher explicitly added to the machine's
            // Trusted People store. In either case App Installer still makes
            // the final trust decision; this never modifies Windows trust.
            if SIGNER_SHA256.is_some_and(in_machine_trusted_people) {
                Ok(())
            } else {
                Err(format!(
                    "Windows doesn't trust this package's publisher (0x{status:08X}). Ask your org admin for the verified public .cer and have it added to Local Computer → Trusted People, then try again. Nothing was installed."
                ))
            }
        }
        _ => Err(format!(
            "Windows couldn't verify this package (0x{status:08X}). Nothing was installed. Ask your org admin for a new package."
        )),
    };
    if result.is_err() {
        record(Diagnostic::WindowsTrustRejected { code: status });
    }
    result
}

fn in_machine_trusted_people(pin: &str) -> bool {
    unsafe {
        let store = CertOpenStore(
            CERT_STORE_PROV_SYSTEM_W,
            0,
            0,
            CERT_SYSTEM_STORE_LOCAL_MACHINE
                | CERT_STORE_READONLY_FLAG
                | CERT_STORE_OPEN_EXISTING_FLAG,
            windows_sys::core::w!("TrustedPeople").cast(),
        );
        if store.is_null() {
            return false;
        }
        let mut cert = ptr::null_mut();
        let found = loop {
            // Enumeration frees the preceding certificate context.
            cert = CertEnumCertificatesInStore(store, cert);
            if cert.is_null() {
                break false;
            }
            let bytes =
                std::slice::from_raw_parts((*cert).pbCertEncoded, (*cert).cbCertEncoded as usize);
            if digest_hex(&Sha256::digest(bytes)).eq_ignore_ascii_case(pin) {
                CertFreeCertificateContext(cert);
                break true;
            }
        };
        CertCloseStore(store, 0);
        found
    }
}

fn ensure_package(package: &Package, length: u64, digest: [u8; 32]) -> Result<(), String> {
    let actual = digest_hex(&digest);
    if length == package.bytes && actual.eq_ignore_ascii_case(&package.sha256) {
        Ok(())
    } else {
        Err("Package integrity check failed. Nothing was installed.".into())
    }
}

fn digest_hex(digest: &[u8]) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn system_curl() -> Result<PathBuf, String> {
    let mut buffer = [0_u16; 1024];
    let n = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if n == 0 || n >= buffer.len() {
        return Err("Could not resolve the Windows system directory.".into());
    }
    Ok(PathBuf::from(std::ffi::OsString::from_wide(&buffer[..n])).join("curl.exe"))
}

fn curl_to(url: &Url, sink: &mut impl Write, limit: u64) -> Result<(u64, [u8; 32]), String> {
    // No shell, redirects, ambient curl configuration, or caller-supplied
    // credential headers. curl inherits Windows' HTTPS trust on stock Windows.
    let mut command = Command::new(system_curl()?);
    command.args([
        "-q",
        "--silent",
        "--fail",
        "--no-netrc",
        "--proto",
        "=https,http",
        "--connect-timeout",
        "8",
        "--max-time",
        "240",
        "--header",
        "Cache-Control: no-cache",
        "--url",
        url.as_str(),
    ]);
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .spawn()
        .map_err(|_| "Could not start Windows' download tool.")?;
    let result = (|| {
        let stdout = child
            .stdout
            .as_mut()
            .ok_or("Could not read the download.")?;
        let mut hash = Sha256::new();
        let mut length = 0_u64;
        let mut buffer = [0_u8; 32 * 1024];
        loop {
            let n = stdout
                .read(&mut buffer)
                .map_err(|_| "Download ended unexpectedly.")?;
            if n == 0 {
                break;
            }
            length += n as u64;
            if length > limit {
                return Err("Download exceeded its declared size.");
            }
            hash.update(&buffer[..n]);
            sink.write_all(&buffer[..n])
                .map_err(|_| "Could not write the download.")?;
        }
        Ok((length, hash.finalize().into()))
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|_| "Could not finish the download.")?;
    let data = result?;
    if !status.success() {
        return Err("The update server could not be reached or returned an error.".into());
    }
    Ok(data)
}

fn open_package(path: &Path) -> Result<(), String> {
    let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let open: Vec<_> = "open".encode_utf16().chain([0]).collect();
    let result = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            open.as_ptr(),
            path.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        record(Diagnostic::InstallerOpenFailed {
            code: result as usize as u32,
        });
        return Err("Windows App Installer could not open the verified package. Check that App Installer is available.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins_require_https_except_for_loopback_and_never_include_credentials() {
        assert_eq!(
            release_origin("https://org.example/journal")
                .unwrap()
                .as_str(),
            "https://org.example/journal/"
        );
        assert!(release_origin("http://127.0.0.1:8080").is_some());
        assert!(release_origin("http://org.example").is_none());
        assert!(release_origin("https://u:p@org.example").is_none());
        assert!(release_origin("file:///C:/release").is_none());
        assert!(release_origin("https://org.example/?token=x").is_none());
    }

    #[test]
    fn package_requires_exact_signed_length_and_digest() {
        let bytes = b"a signed package";
        let digest: [u8; 32] = Sha256::digest(bytes).into();
        let package = Package {
            bytes: bytes.len() as u64,
            sha256: digest_hex(&digest),
        };
        assert!(ensure_package(&package, package.bytes, digest).is_ok());
        assert!(ensure_package(&package, package.bytes - 1, digest).is_err());
        assert!(
            ensure_package(&package, package.bytes, Sha256::digest(b"tampered").into()).is_err()
        );
    }

    #[test]
    fn unsigned_feed_cannot_offer_a_windows_package() {
        let feed = br#"{"manifest":"{\"schema\":1,\"revision\":9,\"notes\":\"Unsigned\"}","signature":""}"#;
        assert!(verify_release(feed, &"ab".repeat(32)).is_err());
        assert!(verify_release(feed, "").is_err());
    }
}
