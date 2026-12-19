# Local crash diagnostics

CrabTime Dev on Windows automatically keeps a small breadcrumb file for recent runs. **Lab → Sandbox → Show diagnostic logs** reveals the folder. A local unpackaged build can opt in with `--diagnostics`. The Studio browser does not collect crash reports.

Nothing uploads or messages a Delta thread. After reporting a crash in this thread, the agent can read the report on the same development machine. To share one manually, run this in PowerShell 7 from the repo:

```powershell
.\scripts\read-diagnostics.ps1
```

This prints the latest run that reported a panic, matched a Windows crash event, or ended without a clean shutdown. Use `-Latest` to inspect the most recent run regardless of how it ended. The script matches the Windows Application Error by process ID and process creation time, and includes only the faulting module name, exception code, and offset. An unclean exit without a matching Windows event may be a forced close or power loss, not necessarily a crash.

The report contains the release number, app mode, timestamps, app and updater checkpoints, and the Rust source filename and line if a panic hook ran. It does **not** collect tokens, editor identities, draft text, URLs, raw panic messages, stack dumps, or memory dumps. Each file has a fixed checkpoint budget. CrabTime retains about 20 recent logs per folder and doesn't delete a log held open by a running client. For packaged builds, logs are under the package's `LocalState\Diagnostics`, so installing the next revision preserves them. Setup and loose builds use `%LOCALAPPDATA%\CrabTime\Diagnostics`.
