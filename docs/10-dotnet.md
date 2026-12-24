# 10 — .NET library (`XxmiLang`)

Add XXMI / 3DMigoto `.ini` linting and analysis to your own C# project. This is a delivered extra outside the milestones in `09-roadmap.md`.

## What it is

A thin, typed client over the `xxmi` binary. It does not parse, resolve or lint anything itself (`CLAUDE.md`: "One core, many frontends"): it starts `xxmi lint --format json` or `xxmi lsp --stdio`, speaks their protocols and gives you C# types. Results are identical to the CLI and the editors, and a new rule or spec update reaches your app by updating the runtime package.

- **`XxmiLinter`** (`IXxmiLinter`): lint files and folders in a batch (`LintAsync`), one file (`LintFileAsync`) or text you hold in memory (`LintTextAsync`); one process per call. Use it for batch work and CI-like checks.
- **`XxmiLanguageService`** (`IXxmiLanguageService`): one long-lived language server. Use it for an editor-like experience: diagnostics for text you hold in memory, hover, go to definition, references, completion, outline, rename, quick fixes.

Not included yet: a `XxmiQuery` wrapper. `xxmi query` exists now (`04-cli.md`, "Implemented so far"), including `--json`, so the wrapper can be added.

## Packages

| Package | Contents |
|---|---|
| `XxmiLang.Core` | The definitions, with no process or file access: result types (`XxmiDiagnostic`, `LintResult`, `TextRange`, `QuickFix`, `TextEdit`, `HoverResult`, `XxmiLocation`, `CompletionItem`, `OutlineSymbol`, `RenameCheck`, `WorkspaceEdit`, `XxmiCodeAction`), `TextEdits.Apply`, the interfaces `IXxmiLinter` and `IXxmiLanguageService`, and `XxmiJsonContext` (System.Text.Json source generation). Reference it alone to write code or fakes against the interfaces |
| `XxmiLang` | The implementation, depending on `XxmiLang.Core`: `XxmiLinter`, `XxmiLanguageService`, the JSON-RPC client, `XxmiBinaryLocator`, `XxmiOptions` and the exceptions |
| `XxmiLang.Native.win-x64`, `.win-arm64`, `.linux-x64`, `.linux-arm64` | `runtimes/<rid>/native/xxmi[.exe]`: the self-contained single-file binary (about 2.6 MB; no Node needed). Each package is far below nuget.org's 250 MB limit. No macOS package is published for now (the last ones are 1.0.1): on a Mac, set `XXMI_PATH` to `xxmi` from the release's macOS zip |

All target `net10.0` and have the repo's release version (`rust/Cargo.toml`, `[workspace.package]`), so the library, the binary and the CLI always match. Licence: GPL-3.0-or-later. Each package has its own README, description and tags, and release notes pointing at the GitHub release. `XxmiLang` and `XxmiLang.Core` also publish symbol packages (`.snupkg`, source-linked to GitHub) so you can step into them.

## Install

### From nuget.org

[![XxmiLang](https://img.shields.io/nuget/v/XxmiLang?logo=nuget)](https://www.nuget.org/packages/XxmiLang)

```bash
dotnet add package XxmiLang
dotnet add package XxmiLang.Native.win-x64        # the platform(s) you ship
```

Add `XxmiLang` plus one `XxmiLang.Native.<rid>` per platform your app runs on (`win-x64`, `win-arm64`, `linux-x64`, `linux-arm64`; on a Mac, use `xxmi` from the release zip through `XXMI_PATH`, or pack your own, see below). Each adds one binary (about 2.6 MB). If you publish per platform (`dotnet publish -r linux-x64`) NuGet only takes the matching one. There is no meta package that pulls in all four (`XxmiLang.All` existed in 0.1.1 only and was removed in 0.1.2).

GitHub Packages (the repo's "Packages" sidebar) is a mirror for visibility. Installing from it needs a source `https://nuget.pkg.github.com/xxmi-lang/index.json` and a GitHub token with `read:packages`, even for public packages; nuget.org needs nothing, so prefer it.

### From a build, without nuget.org

The `.nupkg` files are published to nuget.org (and mirrored to GitHub Packages); GitHub releases don't carry them. Until a
version is on nuget.org, or to try a change, pack them from a clone of this repo and add the
folder as a local feed (`dotnet nuget add source ~/xxmi-nupkgs --name xxmi-local`, once per
machine, or put a `nuget.config` next to your `.slnx`):

```bash
pnpm build:binaries --target host      # needs Rust
node scripts/pack-dotnet.ts --host --out ~/xxmi-nupkgs  # XxmiLang.Core, XxmiLang + this machine's runtime package
node scripts/smoke-dotnet.ts --feed ~/xxmi-nupkgs       # optional: installs them in a fresh app and lints a fixture
```

(`node scripts/pack-dotnet.ts` without `--host` packs the four release runtime packages from the binaries of `pnpm build:binaries`. NuGet caches packages by id and version: if you repack the same version, delete `~/.nuget/packages/xxmilang*` first.)

Or skip NuGet and reference the project: `<ProjectReference Include="…/xxmi-lang/dotnet/src/XxmiLang/XxmiLang.csproj" />` (it brings `XxmiLang.Core`) plus `XXMI_PATH` pointing at `dist/bin/xxmi`.

## Lint

```csharp
using XxmiLang;

IXxmiLinter linter = new XxmiLinter();                         // XxmiOptions: ExecutablePath, WorkingDirectory
LintResult result = await linter.LintAsync(new[] { @"C:\XXMI\ZZMI\Mods\MyMod" });

foreach (var (path, d) in result.AllDiagnostics)
    Console.WriteLine($"{path}:{d.Range.Start.Line + 1}:{d.Range.Start.Character + 1}  {d.Severity}  {d.Id}  {d.Message}");

Console.WriteLine($"{result.Summary.Files} files, {result.ErrorCount} errors, {result.WarningCount} warnings");
```

- `LintAsync(IEnumerable<string> paths, LintOptions? options = null, CancellationToken ct = default)`: a batch of files and folders in one process; folders are walked like the DLL does (`DISABLED*` is skipped unless named directly). An empty list throws `ArgumentException` (pass `"."` to lint the working directory).
- `LintFileAsync(path)`: one file from disk.
- `LintTextAsync(path, text)`: lints `text` as if it were the file at `path`, in one process that reads the text from stdin (`xxmi lint --stdin --stdin-path <path>`, `04-cli.md`). The path decides the namespace and the package, so `[TextureOverrideBody]` in `…\Mods\MyMod\mod.ini` is the same symbol as when linting the file; it need not exist and the text wins over the disk.
- `LintResult`: `Files` (`LintFile`: absolute `Path`, `Encoding`, `Diagnostics`), `Summary` (`Files`, `Error`, `Warning`, `Info`, `Hint`), `HasErrors`, `AllDiagnostics`.
- `XxmiDiagnostic`: `Id` (`XM201`), `Severity`, `Message`, `Range` (0-based line and UTF-16 column, `End` exclusive), `Fix` (`Title` and `Edits`, or null). Apply fixes with `TextEdits.Apply(text, fix.Edits)`.
- `LintOptions`: `Rules` (only these rule ids). Where the binary is and the working directory are `XxmiOptions` (constructor of `XxmiLinter`).
- **Findings are not an error.** Exit code 1 (errors found) still returns a `LintResult`. Exit codes 2 and up (a path that doesn't exist, an internal error) throw `XxmiProcessException` with `ExitCode` and `StandardError`. A command line too long for Windows is split over several runs and merged.

## Language service

```csharp
await using var service = new XxmiLanguageService();
service.DiagnosticsPublished += (_, e) => Console.WriteLine($"{e.Path}: {e.Diagnostics.Count} diagnostics");
service.ServerExited += (_, e) => Console.WriteLine($"server died (exit {e.ExitCode}):\n{e.StandardError}");

// The mod folder, or better the XXMI install above it (the one with d3dx.ini), so library references resolve.
await service.StartAsync(@"C:\XXMI\ZZMI\Mods\MyMod");

var path = @"C:\XXMI\ZZMI\Mods\MyMod\mod.ini";
await service.OpenDocumentAsync(path);                    // text from disk; pass text to use your own
await service.UpdateDocumentAsync(path, editedText);      // in memory; never written to disk

IReadOnlyList<XxmiDiagnostic> diagnostics = await service.GetDiagnosticsAsync(path);
HoverResult? hover = await service.GetHoverAsync(path, line: 4, character: 1);       // 0-based
XxmiLocation? definition = await service.GetDefinitionAsync(path, 5, 10);             // may be in Core/Lib/…
IReadOnlyList<XxmiLocation> references = await service.FindReferencesAsync(path, 8, 5);
IReadOnlyList<CompletionItem> items = await service.GetCompletionsAsync(path, 10, 6);
IReadOnlyList<OutlineSymbol> outline = await service.GetOutlineAsync(path);

RenameCheck check = await service.PrepareRenameAsync(path, 8, 14);                    // CanRename, Placeholder, Message
if (check.CanRename)
{
    WorkspaceEdit edit = await service.RenameAsync(path, 8, 14, "Shared");           // Changes: path -> edits
}
IReadOnlyList<XxmiCodeAction> fixes = await service.GetCodeActionsAsync(path, diagnostics[0].Range);
```

- Every method is async, takes a `CancellationToken`, and works with local file paths and 0-based positions. The service is `IAsyncDisposable` (graceful `shutdown`/`exit`; the process tree is killed after `XxmiOptions.ShutdownTimeout`, 10 s; `Timeout.InfiniteTimeSpan` waits without limit) and `IDisposable` (kill).
- `StartAsync(workspaceRoot)` starts `xxmi lsp --stdio`. The server indexes every `.ini` below the root in the background (up to 5,000 files); requests wait for that, so the first answer on a large folder is slower. `ServerVersion` and `ServerProcessId` are available once it runs.
- **`GetDiagnosticsAsync` is current.** It waits until the server has processed every change you sent, then returns the diagnostics for that text. Use the `DiagnosticsPublished` event if you prefer pushes; it is raised on a thread-pool thread, in order, and always carries the full list for one document.
- `XxmiRequestException` is the server refusing a request (`RenameAsync` of a library symbol). `PrepareRenameAsync` reports the same refusal as `CanRename = false` with a `Message`.
- Requests time out after `XxmiOptions.RequestTimeout` (60 s) with `TimeoutException`. A write to the server's stdin that outlasts the same limit (a server that stopped reading) kills the process and fails with `XxmiServerExitedException`. `StartAsync` times out the same way if the server never answers `initialize`.
- `XxmiLinter` kills a `xxmi` process that runs longer than `XxmiOptions.ProcessTimeout` (2 min per process; a `LintAsync` batch is one process) and throws `XxmiProcessException`.
- Diagnostics are matched to documents by path, so a server that echoes a URI with another drive-letter case or percent-encoding still reaches `GetDiagnosticsAsync`.
- **Crashes.** If the process ends without `StopAsync` or disposal, `ServerExited` is raised (exit code and the last stderr lines), pending and later calls throw `XxmiServerExitedException`, and `IsRunning` is false. `StartAsync` again starts a new process and re-opens every document with its latest text. `RestartAsync` does the same on demand. `StopAsync` forgets the documents.
- Calls on a document that isn't open throw `InvalidOperationException`; a service that isn't started does too.
- Thread safety: the service can be used from several threads. Document changes are sent in the order they take the internal lock, so don't update the same document from two threads at once.

## Where the binary comes from

In this order; the first match wins:

1. `XxmiOptions.ExecutablePath` (a file, or a folder containing `xxmi`; on Windows `.exe` may be left off).
2. The `XXMI_PATH` environment variable (same).
3. `runtimes/<rid>/native/xxmi[.exe]` next to `XxmiLang.dll` or the app (what the runtime packages install), and `xxmi[.exe]` itself next to them (what a `-r <rid>` publish produces). `<rid>` is `win`/`linux`/`osx` plus `x64`/`arm64`, from `RuntimeInformation`.
4. `xxmi` on `PATH`.

An explicit setting (1 or 2) that points at nothing is an error and doesn't fall through, so a typo can't silently run another binary. If nothing is found, `XxmiBinaryNotFoundException` lists every place that was tried (`Tried`). `XxmiBinaryLocator.Resolve()` runs the same lookup if you want to check it at startup.

What the runtime package does in your project (verified with a fresh app and a local feed, no `XXMI_PATH`):

| Command | Where `xxmi` ends up |
|---|---|
| `dotnet build`, `dotnet run` | `bin/<cfg>/<tfm>/runtimes/<rid>/native/xxmi` |
| `dotnet publish` | `publish/runtimes/<rid>/native/xxmi` |
| `dotnet publish -r <rid>`, also with `PublishSingleFile` | next to the app (`publish/xxmi`) |

NuGet does the copying; there is no custom MSBuild targets file.

## Platform notes

- **Linux and macOS: the exec bit.** NuGet doesn't restore Unix permissions reliably. Before the first run of a packaged binary the library sets the execute bit (`File.SetUnixFileMode`; it needs to own the file, which it does in `~/.nuget/packages` and in your output folder). If you copy `xxmi` around yourself, `chmod +x` it. A failure to start produces an `XxmiProcessException` that says so.
- **macOS: Gatekeeper.** The binary is not signed or notarized. Files that arrive through NuGet aren't quarantined, so the packages work as is. A binary you download in a browser gets `com.apple.quarantine`, and macOS refuses to run it ("cannot be opened because the developer cannot be verified"): run `xattr -d com.apple.quarantine /path/to/xxmi` (or right-click, Open once).
- **Windows.** `xxmi.exe` is unsigned, so SmartScreen may warn on a file downloaded in a browser ("Unblock" in Properties), and some antivirus products scan the first launch slowly. NuGet-delivered files aren't marked. Keep the app out of folders your antivirus watches closely if the first lint is slow.
- **Linux libc.** The Linux binaries are statically linked (musl), so they don't need glibc.
- **Architectures.** x64 and arm64 only. On another machine `XxmiBinaryLocator.CurrentRuntimeIdentifier()` is null and the lookup reports "no xxmi build".
- **.NET 10 only.** The packages target `net10.0`; there is no `netstandard2.0` or older-.NET build.
- **Trimming and Native AOT** are supported. Both managed libraries set `IsAotCompatible` with the trim, AOT and single-file analyzer warnings (IL2xxx, IL3xxx) as errors. All JSON goes through `XxmiJsonContext` (System.Text.Json source generation, covering the lint output, the JSON-RPC envelopes and the LSP parameters and results); there is no reflection-based serialization, `dynamic` or `Activator`. The sample publishes with `dotnet publish -c Release -r <rid> -p:PublishAot=true` with zero warnings, and CI runs the native executable on Linux and Windows. The `xxmi` binary stays a separate file: a `-r <rid>` publish puts it next to the executable. If you serialize the result types yourself, use `XxmiJsonContext.Default` rather than reflection.

## Design choices

- **A thin client, not a port.** All language logic stays in `xxmi-core`. The library only builds command lines, parses the stable JSON (`schema/lint-output.v1.json`; `XxmiLinter` refuses a `version` it doesn't know) and speaks LSP.
- **A hand-written JSON-RPC client** (a few hundred lines: `Content-Length` framing, requests with cancellation, notifications, answering server requests) instead of StreamJsonRpc. The surface needed is tiny, and StreamJsonRpc pulls in Nerdbank.Streams, Newtonsoft.Json and more, which is heavy for a library whose job is to be easy to add. It is covered by in-memory pipe tests.
- **The LSP over the CLI binary.** `xxmi lsp --stdio` (the CLI's subcommand; `xxmi-lsp` still exists for editors) means one binary per platform instead of two.
- **No long-lived lint server for `XxmiLinter`.** One process per call costs a few hundred milliseconds of startup, and keeps the linter stateless. Use the language service when you lint repeatedly.

## Testing

`dotnet/` holds the solution `XxmiLang.slnx`: `XxmiLang.Core`, `XxmiLang`, the packaging projects, `XxmiLang.Core.Tests` (xUnit; JSON round-trips through the source-generated context, text edits, interface contracts), `XxmiLang.Tests` (lint, every language service request, crash and restart, binary resolution, the JSON-RPC layer, and hang guards against a fake misbehaving server), `XxmiLang.FakeServer` (the fake `xxmi` those hang-guard tests run) and `samples/XxmiLang.Sample`.

```bash
pnpm build:binaries --target host
XXMI_PATH=$PWD/dist/bin/xxmi dotnet test dotnet/XxmiLang.slnx
dotnet build dotnet/XxmiLang.slnx -warnaserror                                  # trim/AOT analyzers included

XXMI_PATH=$PWD/dist/bin/xxmi dotnet run --project dotnet/samples/XxmiLang.Sample -- lint fixtures/lsp/package/Mods/MyMod
XXMI_PATH=$PWD/dist/bin/xxmi dotnet run --project dotnet/samples/XxmiLang.Sample -- hover fixtures/lsp/package/Mods/MyMod/mod.ini 5 2

# Native AOT: one native executable, no .NET runtime needed
dotnet publish dotnet/samples/XxmiLang.Sample -c Release -r osx-arm64 -p:PublishAot=true -o /tmp/xxmi-aot
XXMI_PATH=$PWD/dist/bin/xxmi /tmp/xxmi-aot/XxmiLang.Sample lint fixtures/rules/XM201/bad.ini
```

Without `XXMI_PATH`, the tests use `dist/bin/xxmi` if it exists. CI runs the tests, the warnings-as-errors build and the Native AOT publish of the sample (running the native executable for lint and hover) on Linux and Windows, then packs this machine's runtime package and installs it in a fresh app with no `XXMI_PATH` (`scripts/smoke-dotnet.ts`).

## Releasing

To release, bump the version in the files the last release commit touched (the VS Code `package.json`, `plugin.json`, `rust/Cargo.toml` and `Cargo.lock`) and merge to `main`. `tag-release.yml` sees the change to `version.ts`, creates the annotated tag `v<VERSION>` unless it exists, and calls `release.yml` for it (a tag pushed with `GITHUB_TOKEN` triggers no workflow, so it cannot rely on the tag push). Pushing a `v*` tag by hand still runs `release.yml` directly, and running `tag-release.yml` manually retries a bump whose tag is missing. It builds no macOS files; add those afterwards from a Mac, as described below.

`release.yml` runs `scripts/pack-dotnet.ts` after the binaries are built and smoke-tests the packages on Linux and Windows. The `.nupkg` files are not attached to the GitHub release (which carries the per-platform zips and the `.vsix`); they travel to the `nuget` job as a workflow artifact and go to nuget.org from there (`XxmiLang.Core`, the runtime packages and `XxmiLang`, in that order). The `nuget` job is separate, so a failed push can be re-run on its own. The `github-packages` job (the reusable `github-packages.yml`) pushes the same artifact, in the same order, to GitHub Packages; it is independent of the `nuget` job, so neither blocks the other.

### Adding the macOS files (maintainers)

GitHub's macOS runners stall, so the macOS binaries are built on a Mac and added once `release.yml` has published the release:

```bash
git fetch --tags && git checkout vX.Y.Z && pnpm install
pnpm release:macos --tag vX.Y.Z --dry-run    # optional: everything except the upload; files in dist/release-macos/<tag>/<run>/upload
pnpm release:macos --tag vX.Y.Z
```

It needs an Apple silicon Mac with Rosetta (`softwareupdate --install-rosetta`), Rust (rustup), and a `gh` that is logged in with write access to the repo. It uploads no binary it hasn't run, so it refuses Intel Macs, which cannot run the `macos-arm64` one. It also refuses to run unless the checkout is clean, is exactly the tag's commit and has the tag's version. It then:

1. downloads the release's `.vsix` and checks it against `SHA256SUMS`, so a damaged release stops it before the build;
2. builds `macos-x64` and `macos-arm64` with the pinned toolchain (rustup installs it and the two targets if they are missing), adds them to the `.vsix`, leaving every other file in it as CI built it, and runs the same smoke tests as `release.yml`; the x64 binary runs through Rosetta;
3. prints the `gh` commands it is about to run, then uploads the two zips, the `.vsix` and then `SHA256SUMS`, and updates the checksum table in the release notes.

Running it again after a complete run is safe: it replaces the macOS files. The folders of earlier runs are not removed; delete `dist/release-macos` once the release is complete.

If it stops during the upload, don't just run it again. `gh release upload --clobber` deletes a file before it uploads the new one, so the `.vsix` or `SHA256SUMS` can be missing, or the two can disagree, and then the command refuses to run. Recover in one of two ways:

- Run all the `gh` commands it printed before the first upload, in order. They are printed even if you stop the run with Ctrl-C, and running one that already succeeded is safe. They use the files in that run's own folder, `dist/release-macos/<tag>/<run>`, which no other run changes, so don't delete it. The last command publishes the release notes as they were during the run: if someone has edited them since, make the same edit in that folder's `work/notes.md` first.
- If those commands or files are gone, re-run the `publish` job of the tag's `release.yml` run, which puts back CI's `.vsix` and `SHA256SUMS`. Then run this command again.

If the `publish` job of `release.yml` is re-run for a tag, run this command again too, because the job puts back the `.vsix` and `SHA256SUMS` without macOS.

The NuGet packages have no macOS runtime: this command publishes to the GitHub release only.

### Publishing (maintainers)

nuget.org uses Trusted Publishing (GitHub OIDC): there is no API key or secret. One-time setup:

1. On nuget.org, sign in, open your account menu → **Trusted Publishing** → add a policy with
   owner `xxmi-lang`, repository `xxmi-lang`, workflow file `release.yml`, environment empty.
   (For package ids that don't exist yet, the policy applies to your account; the first push
   creates them.)
2. Set the repository variable to your nuget.org username (not the email):
   `gh variable set NUGET_USER --body <name> --repo xxmi-lang/xxmi-lang`.
3. Publish: for a release whose `nuget` job was skipped, re-run only that job (Actions → the
   release run → the `nuget` job → Re-run), or release a new version. The job requests an OIDC token
   (`id-token: write`, on that job only), `NuGet/login@v1` exchanges it for a short-lived key,
   and `dotnet nuget push --skip-duplicate` pushes the packages.

If `NUGET_USER` is not set, the job logs `NUGET_USER repository variable not set; skipping
nuget.org push` as a warning and succeeds without pushing.

### GitHub Packages mirror (maintainers)

`github-packages.yml` downloads the `nupkg` artifact of a release run and pushes it to `https://nuget.pkg.github.com/xxmi-lang/index.json` with the workflow's `GITHUB_TOKEN` (`packages: write`; no secret to set up) and `--skip-duplicate`. The packages carry `RepositoryUrl` (`dotnet/Directory.Build.props`), which is how GitHub links them to this repo and lists them in its sidebar. Release runs call it from the `github-packages` job automatically.

To backfill a release that was published before the mirror existed (or to re-push), pass its release run id:

```bash
gh workflow run github-packages.yml -f run_id=<release run id>
gh run list --workflow github-packages.yml    # then: gh run watch <id>
```

The artifact must still exist (GitHub keeps artifacts 90 days by default). A package created by the push is private or inherits the repo's visibility depending on the org settings; check `gh api /orgs/xxmi-lang/packages?package_type=nuget` (`visibility`) and, if needed, set it to public under org → Packages → package → Package settings → Danger Zone → Change visibility.
