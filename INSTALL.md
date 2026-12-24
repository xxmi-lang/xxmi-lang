# Installing xxmi-lsp and xxmi

Two programs, both single files with nothing else to install (no Node, no Python):

- **`xxmi-lsp`**, the language server. Editors (Kate, Claude Code, Neovim, …) run it to show
  errors, go to definition, rename and so on.
- **`xxmi`**, the command-line linter (`xxmi lint path/to/mod`). Optional, but handy.

**VS Code users don't need either.** The extension has the server built in; skip to
[VS Code](#vs-code).

Jump to: [Arch / CachyOS](#arch-linux-cachyos-manjaro-endeavouros) ·
[Other Linux](#other-linux-distributions) · [Windows](#windows) · [macOS](#macos) ·
[Editors](#set-up-your-editor) · [Updating](#updating-and-uninstalling) ·
[Troubleshooting](#troubleshooting)

## Which file do I need?

Every release has one zip per system at
[github.com/xxmi-lang/xxmi-lang/releases/latest](https://github.com/xxmi-lang/xxmi-lang/releases/latest).
Each zip holds both programs (`xxmi-lsp` and `xxmi`, `.exe` on Windows), a `LICENSE`, a
`README.txt` and an `editors/` folder with editor config (see [Neovim](#neovim) and
[Kate](#kate)). `<version>` below is the release number, e.g. `0.1.1`.

| System                                      | Zip                                                                       |
| ------------------------------------------- | ------------------------------------------------------------------------- |
| Linux, Intel/AMD (`uname -m` says `x86_64`) | `xxmi-<version>-linux-x64.zip`                                            |
| Linux, ARM (`aarch64`)                      | `xxmi-<version>-linux-arm64.zip`                                          |
| Windows, Intel/AMD                          | `xxmi-<version>-windows-x64.zip`                                          |
| Windows on ARM (Snapdragon)                 | `xxmi-<version>-windows-arm64.zip`                                        |
| macOS, Apple Silicon                        | `xxmi-<version>-macos-arm64.zip`, [added shortly after a release](#macos) |
| macOS, Intel                                | `xxmi-<version>-macos-x64.zip`, [added shortly after a release](#macos)   |

The commands below download the right zip and put the two programs where editors look for
them, under their plain names `xxmi-lsp` / `xxmi`. They look up the latest version themselves.

## Arch Linux, CachyOS, Manjaro, EndeavourOS

There's no AUR package yet; install into `~/.local/bin`, which needs no root.

1. **Download and extract** (Intel/AMD; on ARM replace `linux-x64` with `linux-arm64`). Needs
   `curl` and `unzip`:

   ```bash
   mkdir -p ~/.local/bin
   version=$(curl -fsSL -o /dev/null -w '%{url_effective}' https://github.com/xxmi-lang/xxmi-lang/releases/latest | sed 's#.*/v##')
   base=https://github.com/xxmi-lang/xxmi-lang/releases/download/v$version
   curl -fL -o /tmp/xxmi.zip "$base/xxmi-$version-linux-x64.zip"
   unzip -o /tmp/xxmi.zip xxmi xxmi-lsp -d ~/.local/bin
   ```

   The programs keep their executable bit from the zip.

2. **Put `~/.local/bin` on your PATH**, if it isn't already (`echo $PATH` shows it). This is
   for using `xxmi` in a terminal. Editors started from the desktop may not see it, so Kate gets
   the full path instead ([why](#what-putting-it-on-path-does-and-doesnt-do)).
   - **CachyOS uses fish by default.** Run once:

     ```fish
     fish_add_path ~/.local/bin
     ```

   - bash: `echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.bashrc`
   - zsh: `echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc`

   Then open a new terminal.

3. **Check:**

   ```bash
   xxmi-lsp --version
   xxmi lint --help
   ```

4. **Editor:** for Kate, run `sudo pacman -S kate`, then follow [Kate](#kate). For VS Code,
   see [VS Code](#vs-code); Arch's `code` package and VSCodium both use Open VSX.

## Other Linux distributions

Debian, Ubuntu, Mint, Pop!_OS, Fedora, openSUSE, Bazzite and others use the same files and the
same steps as [Arch](#arch-linux-cachyos-manjaro-endeavouros). Only the editor install differs:

| Distro                 | Kate                                   | curl, if missing        |
| ---------------------- | -------------------------------------- | ----------------------- |
| Debian / Ubuntu / Mint | `sudo apt install kate`                | `sudo apt install curl` |
| Fedora                 | `sudo dnf install kate`                | (installed)             |
| openSUSE               | `sudo zypper install kate`             | (installed)             |
| Any (Flatpak)          | `flatpak install flathub org.kde.kate` |                         |

On Ubuntu and Fedora, `~/.local/bin` is already on the PATH once the folder exists; log out and
back in after creating it.

**Flatpak Kate** runs in a sandbox and can't see `~/.local/bin` directly. In its LSP settings,
try starting the host binary through `flatpak-spawn` (untested; it needs the Kate Flatpak to be
allowed to talk to the host):
`"command": ["flatpak-spawn", "--host", "xxmi-lsp", "--stdio"]`. If that doesn't work, the
distro's Kate package is the simpler route.

**Alpine and other musl-based systems:** the Linux binaries are statically linked (musl), so they don't need glibc.

## Windows

In **PowerShell** (not as admin). On Windows on ARM, replace `windows-x64` with
`windows-arm64`.

```powershell
$dir = "$env:LOCALAPPDATA\Programs\xxmi"
New-Item -ItemType Directory -Force $dir | Out-Null

# Windows PowerShell 5.1 defaults to old TLS versions; GitHub needs TLS 1.2.
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$ProgressPreference = 'SilentlyContinue'   # makes Invoke-WebRequest much faster in 5.1

$release = Invoke-RestMethod 'https://api.github.com/repos/xxmi-lang/xxmi-lang/releases/latest'
$version = $release.tag_name -replace '^v', ''
$zip = Join-Path $env:TEMP "xxmi-$version.zip"
$tmp = Join-Path $env:TEMP "xxmi-$version"
Invoke-WebRequest "https://github.com/xxmi-lang/xxmi-lang/releases/download/v$version/xxmi-$version-windows-x64.zip" -OutFile $zip

# Extract to a temp folder, then copy only the two programs.
if (Test-Path $tmp) { Remove-Item $tmp -Recurse -Force }
Expand-Archive $zip -DestinationPath $tmp -Force
Copy-Item "$tmp\xxmi.exe", "$tmp\xxmi-lsp.exe" -Destination $dir -Force
Unblock-File "$dir\xxmi-lsp.exe", "$dir\xxmi.exe"
Remove-Item $zip, $tmp -Recurse -Force

# Add the folder to your user PATH (once).
$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if (($userPath -split ';') -notcontains $dir) {
  [Environment]::SetEnvironmentVariable('Path', "$userPath;$dir", 'User')
}
```

These steps work in the Windows PowerShell 5.1 that ships with Windows, and in PowerShell 7. The
GitHub API allows 60 unauthenticated requests an hour per IP address; if you hit that, put the
version number in `$version` by hand (see the releases page).

Close and reopen the terminal (and your editor), then check with `xxmi-lsp --version`.

If you downloaded the files with a browser instead, Windows SmartScreen may warn the first time
you run them, because they aren't code-signed. Choose "More info" → "Run anyway", or run
`Unblock-File` on them as above.

## macOS

Apple Silicon (M1 or newer). On an Intel Mac, replace `macos-arm64` with `macos-x64`.

```bash
mkdir -p ~/.local/bin
version=$(curl -fsSL -o /dev/null -w '%{url_effective}' https://github.com/xxmi-lang/xxmi-lang/releases/latest | sed 's#.*/v##')
base=https://github.com/xxmi-lang/xxmi-lang/releases/download/v$version
curl -fL -o /tmp/xxmi.zip "$base/xxmi-$version-macos-arm64.zip"
unzip -o /tmp/xxmi.zip xxmi xxmi-lsp -d ~/.local/bin
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc   # once; zsh is the macOS default
```

Open a new terminal and check with `xxmi-lsp --version`.

The macOS files are built on a maintainer's Mac and added shortly after each release. If the
download fails with a 404, they aren't there yet: try again later, take the previous release, or
[build from source](#build-from-source-on-a-mac). The `.vsix` gets its macOS binaries at the same
time, so if the VS Code extension says it has no bundled server, download the `.vsix` again.

The binaries aren't notarized by Apple. Files downloaded with `curl` as above run as they are.
If you downloaded them with a browser and macOS says it "can't be opened", either allow it in
System Settings → Privacy & Security → "Open Anyway", or run
`xattr -d com.apple.quarantine ~/.local/bin/xxmi-lsp ~/.local/bin/xxmi`.

### Build from source on a Mac

You need Xcode's command line tools, Rust (rustup), Node 22.18 or newer, and pnpm:

```bash
xcode-select --install                          # once; skip if already installed
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # once: Rust
. "$HOME/.cargo/env"                            # makes cargo available in this terminal
git clone https://github.com/xxmi-lang/xxmi-lang.git && cd xxmi-lang
pnpm build:binaries --target host               # writes dist/bin/xxmi and dist/bin/xxmi-lsp
mkdir -p ~/.local/bin && cp dist/bin/xxmi dist/bin/xxmi-lsp ~/.local/bin/
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc   # once; zsh is the macOS default
```

Open a new terminal and check with `xxmi-lsp --version`. macOS doesn't quarantine a binary you
built yourself, so it runs as it is. Wherever the steps below unzip the release zip, use the
`editors/` folder of your clone instead. The VS Code extension for a Mac is built with
`pnpm install && pnpm --filter ./packages/vscode run package` in the clone; it bundles
`dist/bin/xxmi` from the step above.

## Verify the download (optional)

Each release has a `SHA256SUMS` file covering the zips and the `.vsix`. On Linux (run it before
the `unzip` step, with `$base` and `$version` from above):

```bash
curl -fsSL -o /tmp/SHA256SUMS "$base/SHA256SUMS"
cd /tmp && grep " xxmi-$version-linux-x64.zip\$" SHA256SUMS | sha256sum -c
```

On macOS use `shasum -a 256 -c` instead of `sha256sum -c`. On Windows:
`(Get-FileHash $zip).Hash`, then compare it with the line in `SHA256SUMS`.

## Set up your editor

### What putting it on PATH does, and doesn't do

Installing the binary and adding its folder to PATH only lets programs **find** `xxmi-lsp`.
Each editor still has to be told to **start** it for `.ini` files, which is what the steps below
do:

| Editor                | What it needs besides the binary                                                                                                                                                                                               |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| VS Code               | Nothing: the extension has its own copy and ignores PATH.                                                                                                                                                                      |
| Kate                  | The LSP Client plugin enabled, the server settings pasted in, and the Migoto syntax file. The settings only start the server for files in **Migoto** mode, so a file opened as plain "INI Files" gets no errors or navigation. |
| Claude Code           | The `xxmi` plugin. Its `.lsp.json` says "run `xxmi-lsp` for `.ini`", and the program is found through PATH.                                                                                                                    |
| Neovim, Helix, Zed, … | An entry in that editor's LSP config.                                                                                                                                                                                          |

**PATH changes reach terminals, not always desktop apps.** `fish_add_path`, `~/.bashrc` and
`~/.zshrc` set the PATH for shells you open in a terminal. An app started from the desktop (the
KDE menu, GNOME's overview, the macOS Dock or Finder) gets its PATH from the desktop session
instead, which doesn't read those files. So it may not see `~/.local/bin`, even though
`xxmi-lsp --version` works in your terminal. This trips up CachyOS in particular, where fish is
the default shell and the desktop session never reads fish's config. A program started _from_ a
terminal inherits the terminal's PATH, which is why the same editor can work when launched one
way and not the other.

The reliable fix is to give the editor the **full path** to `xxmi-lsp` instead of relying on
PATH, as the Kate steps below do. Windows is the exception: the PowerShell commands above set
the PATH for the whole user account, and apps you start afterwards see it.

### Open the right folder

Open your **ZZMI folder** (the one with `d3dx.ini`), not just a single mod. References like
`run = CommandList\ZZMI\SetTextures` then resolve against your installed libraries. Opening a
single mod works too; library names then come from a copy bundled with the release.

### VS Code

1. Download `xxmi-lang-<version>.vsix` from the
   [latest release](https://github.com/xxmi-lang/xxmi-lang/releases/latest) and install it:
   Extensions view → `…` → "Install from VSIX…", or run
   `code --install-extension xxmi-lang-<version>.vsix`.
2. For syntax colors, add lupomikti's "3DMigoto INI" extension:
   - **VSCodium, Code-OSS, or Arch's `code` package** (these use Open VSX): run
     `code --install-extension AGMG.migoto-ini` (`codium …` for VSCodium), or search
     "3DMigoto INI" in the Extensions view.
   - **Microsoft VS Code** (it isn't on Microsoft's Marketplace): download the `.vsix` from
     [lupomikti/migoto-vscode releases](https://github.com/lupomikti/migoto-vscode/releases/latest)
     and install it the same way.

The extension doesn't use the `xxmi-lsp` you installed; it has its own copy. To use a specific
binary instead, set `xxmi.lsp.path` in the settings.

### Kate

See [editors/kate/README.md](editors/kate/README.md) for the full steps. In short:

1. Install lupomikti's syntax file for colors:

   ```bash
   mkdir -p ~/.local/share/org.kde.syntax-highlighting/syntax
   curl -fL -o ~/.local/share/org.kde.syntax-highlighting/syntax/migoto.xml \
     https://raw.githubusercontent.com/lupomikti/3dmigoto-ini-extension/main/kate-plugin/syntaxes/migoto.xml
   ```

   On Windows the folder is `%USERPROFILE%\AppData\Local\org.kde.syntax-highlighting\syntax`.

2. Enable Settings → Configure Kate → Plugins → **LSP Client**.
3. In Settings → Configure Kate → LSP Client → **User Server Settings**, paste this, with the
   **full path** to `xxmi-lsp` in `command`
   ([why](#what-putting-it-on-path-does-and-doesnt-do)):

   ```json
   {
     "servers": {
       "migoto": {
         "command": ["/home/YOUR_NAME/.local/bin/xxmi-lsp", "--stdio"],
         "highlightingModeRegex": "^Migoto$",
         "rootIndicationFileNames": ["d3dx.ini", "xxmi.toml"]
       }
     }
   }
   ```

   Get your exact path with `echo ~/.local/bin/xxmi-lsp` in a terminal (on macOS it starts with
   `/Users/` instead of `/home/`). Write it out in full: Kate starts the program directly, not
   through a shell, so `~` and `$HOME` aren't expanded there.

   On Windows, `"command": ["xxmi-lsp.exe", "--stdio"]` works once the PATH step is done. The
   full path also works:
   `"command": ["C:\\Users\\YOU\\AppData\\Local\\Programs\\xxmi\\xxmi-lsp.exe", "--stdio"]`
   (each `\` doubled, as JSON requires).

4. Restart Kate and open a mod `.ini`. If it opens as "INI Files", switch it to **Migoto** in
   Tools → Mode.

### Neovim

Neovim 0.11 or newer. The release zip has an `editors/neovim/` folder with two files. Unzip
that folder from the zip you downloaded above (`/tmp/xxmi.zip` on Linux and macOS), then copy
the files into your config folder:

```bash
unzip -o /tmp/xxmi.zip 'editors/*' -d /tmp/xxmi
mkdir -p ~/.config/nvim/lsp ~/.config/nvim/plugin
cp /tmp/xxmi/editors/neovim/lsp/xxmi.lua ~/.config/nvim/lsp/
cp /tmp/xxmi/editors/neovim/plugin/xxmi.lua ~/.config/nvim/plugin/
```

On Windows, copy the same two files into `%LOCALAPPDATA%\nvim\lsp\` and
`%LOCALAPPDATA%\nvim\plugin\`. The config starts plain `xxmi-lsp`, so the binary must be on
your PATH. Open a mod `.ini` file to check that errors show up. This setup is untested so far.

### Claude Code

```bash
claude plugin marketplace add xxmi-lang/xxmi-lang
claude plugin install xxmi@xxmi-lang
```

The plugin runs the `xxmi-lsp` it finds on PATH, so install it first (above) and start Claude
Code from a new terminal afterwards. After each edit to an `.ini` file, the agent sees the
errors. Starting Claude Code from a terminal also avoids the
[desktop PATH problem](#what-putting-it-on-path-does-and-doesnt-do). If you use it from an app
launched from the desktop instead and the errors don't show up, that's the likely cause.

### Other editors

Any editor with an LSP client (Neovim, Helix, Zed, Sublime LSP, …) can run the server: start
`xxmi-lsp --stdio` for `.ini` files, with the folder that has `d3dx.ini` as the root. We
haven't tested configurations for these yet.

## Updating and uninstalling

- **Update:** run the same download commands again; they replace the files.
  `xxmi-lsp --version` shows what you have.
- **Uninstall:** delete the two files (`~/.local/bin/xxmi-lsp` and `~/.local/bin/xxmi`, or the
  `%LOCALAPPDATA%\Programs\xxmi` folder on Windows). Uninstall the VS Code extension from the
  Extensions view.

## Troubleshooting

- **`xxmi-lsp: command not found` (or "is not recognized").** The folder isn't on your PATH yet:
  repeat the PATH step and open a new terminal. Editors started before you changed the PATH
  keep the old one, so restart them too (on Linux, log out and in).
- **`Illegal instruction` on Linux or Windows x64.** The x64 builds need a CPU from roughly
  2013 or newer (AVX2). Please open an issue; a build for older CPUs can be added.
- **`xxmi-lsp --version` works in a terminal, but Kate (or another editor) can't start it.**
  The editor was started from the desktop and doesn't have your terminal's PATH
  ([explanation](#what-putting-it-on-path-does-and-doesnt-do)). Put the full path in its config,
  e.g. `"command": ["/home/YOUR_NAME/.local/bin/xxmi-lsp", "--stdio"]` in Kate.
- **Kate shows no errors.** Check, in order:
  1. The file is in **Migoto** mode (Tools → Mode). If it says "INI Files", the server isn't
     started for it.
  2. The `command` in the LSP settings is a full path that exists. Check with
     `ls -l /home/YOUR_NAME/.local/bin/xxmi-lsp`.
  3. Kate's **Output** tool view (LSP Client messages) says whether the server started or why it
     failed.
- **"Unresolved … CommandList\ZZMI\…" errors.** Open the ZZMI folder (with `d3dx.ini`) rather
  than only the mod. The tools then read your installed libraries instead of the copy bundled with
  the release, which may be older than your ZZMI.
