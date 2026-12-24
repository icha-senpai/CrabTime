# Release channel and CrabTime Setup

One release revision identifies both client builds. The web app polls the same release feed as Windows; neither client installs anything automatically. The updater is for complete builds, not plug-ins. It does not publish a SpaceTimeDB module, modify drafts, or create a database.

## Develop with the installed app

Use the local development lane to practice installing and shipping updates the same way the org will. **CrabTime Dev** has a separate Windows package identity, so it can't replace a future org installation. Both the Windows package and the web footer show the development release. The lane reuses the reader on `127.0.0.1:8080` and the `crabtime-journal` database on port `3100`.

From the repository root in PowerShell 7:

```powershell
# Once: creates a non-exportable key in your Personal certificate store.
.\scripts\crabtime-dev-publisher.ps1 -Create

# Each release: builds and signs both clients, then activates the next revision
# in the existing local web root. It doesn't upload anything or change the DB.
.\scripts\stage-dev-release.ps1 -Notes 'My next development build'
```

Check the public certificate's SHA-256 against the value printed by the publisher command. If you want Windows to install CrabTime Dev, explicitly import **that public development certificate only** into **Local Computer → Trusted People** (requires an administrator). This is a separate approval from creating the signing key. In elevated PowerShell at the repository root, the equivalent is:

```powershell
Get-FileHash .\target\CrabTimeDevPublisher.cer -Algorithm SHA256
Import-Certificate -FilePath (Resolve-Path .\target\CrabTimeDevPublisher.cer).Path `
    -CertStoreLocation 'Cert:\LocalMachine\TrustedPeople'
```

Open `http://127.0.0.1:8080/releases/1/CrabTimeSetup.exe` for the first development release, or use the Setup link printed when staging. Approve the package in Windows App Installer. After installation, launch **CrabTime Dev** from Start; don't use the loose executable to test the installed app. To test updates, leave one installed app and one web tab open on that revision and run `stage-dev-release.ps1` again. Both offer the next revision; the Windows app still asks for approval. Keep the development signing key and update URL stable so already-installed builds can verify new releases. Existing non-versioned browser tabs need one reload to join this lane.

## Stage a release

Staging runs the locked release workspace tests before signing. Add
`-VisualBaseline <approved-directory> -Chrome <chromium-executable>` to
`stage-release.ps1` or `stage-dev-release.ps1` to require a fresh screenshot
comparison of the candidate web build. Follow the [capture procedure](verification.md#automated-screenshot-comparisons)
first. A failed configured gate stops before activation and leaves evidence
under `target/visual-release-*/`. Without `-VisualBaseline`, staging does not
perform a visual comparison. Ignored integration tests still require their
own disposable databases.

For a smaller web build, pass `-WasmOpt wasm-opt` (or the executable path)
to either staging script. This requires Binaryen 131 and Node 24. The
[optimizer](../scripts/optimize-web.ps1) runs after bindgen, before visual
checks and packaging. It strips debug names and producer metadata, validates
the binary and fails staging if the output is not smaller. Omit the switch
to retain debug names and the original build path. See [measurements](validation.md#gpui-build-and-visual-evidence).

Use PowerShell 7 on Windows, the pinned Rust and `wasm-bindgen` toolchain, and the Windows SDK `makeappx.exe` and `signtool.exe`. Run from the repository root. This stages files under `target/release-channel` without uploading or activating anything on your server:

```powershell
.\scripts\stage-release.ps1 -Revision 1 `
    -Site 'https://crabtime.example.org/' `
    -JournalEndpoint 'https://journal.example.org' -Database 'crabtime-journal' `
    -CertificateThumbprint '<40-character signing certificate thumbprint>' `
    -NotesFile .\target\release-notes.txt
```

The signer must be a code-signing certificate with an accessible private key in the release account's `CurrentUser\My` certificate store. The script never exports or stores that private key. For a private test channel, you can generate an org-specific code-signing certificate on the signing machine:

```powershell
$cert = New-SelfSignedCertificate -Type CodeSigningCert `
    -Subject 'CN=My Org CrabTime' -CertStoreLocation 'Cert:\CurrentUser\My'
$cert.Thumbprint
Export-Certificate -Cert $cert -FilePath .\target\crabtime-publisher.cer
```

Share only the **public** `.cer`; the staging script puts it next to the installer as `CrabTimePublisher.cer` and prints its SHA-256 fingerprint. Confirm that fingerprint with members through a trusted channel before they trust it. To accept a privately signed MSIX, members must explicitly trust the publisher certificate in Windows' **Local Computer → Trusted People** store. This may require administrator approval or an org policy. Do not put the certificate in Trusted Root or disable signature or SmartScreen checks. Members who do not want to install the certificate can just use the web app. Changing the signing certificate or channel URL requires distributing a fresh trusted Setup; existing clients are pinned to the old signer and channel.

If Windows reports `0x800B010A` or `0x800B0109`, check that the package was signed with the correct org certificate and that the exact public certificate is trusted on the installing PC. A certificate in the signing account's **Personal** store is not trusted by other PCs. CrabTime Setup shows this as a publisher trust problem before handing off the package; it never adds trust automatically. Don't trust a temporary smoke-test certificate.

For a browser-only localhost test, use `-WebOnly -Site 'http://127.0.0.1:8083/' -Channel 'release-test'` instead of `-CertificateThumbprint`. This writes a separate static output under `target/release-test`, not a separate journal. An unsigned web-only release cannot replace a signed Windows release on the same channel.

## Activate on your dev server

1. If this revision needs a database feature, first approve and apply the [in-place journal module upgrade](blog.md#upgrading-an-existing-journal). The updater deliberately does not do it on a user's machine.
2. Serve the staged site at the exact `-Site` URL. Upload `releases/<revision>/` first, then `index.html`, then replace `release.json` atomically. Keep older version directories so already-open pages can still load their assets. Serve `index.html` and `release.json` with revalidation or `Cache-Control: no-store`, and immutable version directories with normal long-lived caching. Serve `.wasm` as `application/wasm`.
3. Give Windows members the link to `releases/<revision>/CrabTimeSetup.exe`. Keep the filename: it opens the themed Setup view rather than the journal. They need Windows App Installer to approve the verified MSIX. The release feed and the MSIX are both signed; HTTPS by itself is not used as proof of the Windows publisher.
4. Stage the next release with a greater `-Revision`. The script rejects rewriting a release directory or lowering the active revision. To roll back code, rebuild the known-good source as a **higher** revision. Before any rollback, make sure that source can still read the active journal's data format.

## What members see

- **Browser:** **Update now** reloads the page into the new immutable web build without changing the article URL. A temporary editor sign-in that was not saved by the browser needs to be restored after reload.
- **Windows:** **Update now** downloads the MSIX. CrabTime verifies the feed signature against the pinned certificate and checks the package length and SHA-256 digest. **Open Windows installer** hands the verified package to Windows for approval; no installer is launched from an unverified feed or package. The app and Setup launch without a terminal. For development, `--trace` still writes to redirected output or an existing parent console without opening a new one.
- **Both:** **Later** hides the current offer until a newer release arrives or the app restarts. Unsaved text, a pending draft save, or an open editing operation blocks applying the update. The app checks again after a Windows download, so starting to write while it downloads is safe. Nothing is published on your behalf.
  The [Lab restart check](../crates/ui/src/lab.rs) also consults Sandbox,
  pending Lab work and Shared draft. A local Builder definition that differs
  from the displayed layout blocks restart. Preserve your changes before
  discarding a local draft; an update is not a reason to publish it to peers.
