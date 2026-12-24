# 08 — Editor integration

Priority: **VS Code** and **Kate**. Neovim, Helix and Sublime Text ship configs too (see [Neovim](#neovim), [Helix](#helix) and [Sublime Text](#sublime-text)). Zed works later through its generic LSP support.

Every release zip carries an `editors/` folder with the editor config and `manifest.json` for installers (see `editors/README.md`).

## Relationship to lupomikti's work

`lupomikti/3dmigoto-ini-extensions` provides grammars for VS Code (`migoto-vscode`, language id **`migoto`**, scope `source.migoto`), Kate (`kate-plugin/syntaxes/migoto.xml`, language name **`Migoto`**, extensions `*.ini;*.3dm;*.migoto`), Sublime, Notepad++, Zed and Helix, plus `tree-sitter-migoto`. The author plans an LSP "one day", but has limited time.

Our position: **LSP features on top of their grammars, never competing grammars.** Concretely:

- Use their language ids and names everywhere, so the two stack.
- Credit them in the README and the extension description.
- **PRs to lupomikti's repos: small, general fixes only.** Highlighting fixes to their editor grammars (VS Code, Kate, Sublime) go upstream as PRs from our org forks, `xxmi-lang/3dmigoto-ini-extension` and `xxmi-lang/migoto-vscode`, after testing with each editor's own engine (see "Upstream highlighting PRs" below). General DLL syntax fixes to the tree-sitter grammar may be offered as small PRs, but our parser stays the fork (`01-language-model.md` §2). Everything else stays in our repos, and VS Code gets our own separate extension. We still don't ship competing grammars.

## VS Code (`packages/vscode`)

A thin client, `vscode-languageclient/node`:

- Activates on language `migoto`. Adds the `xxmi.*` settings listed under "As built" below (`xxmi.profile` and `xxmi.packagePath` are planned, not built).
- Bundles the Rust `xxmi` binary for each platform (`bin/<os>-<arch>/`) and starts `xxmi lsp --stdio`, so no separate install is needed. The macOS binaries are added to the released `.vsix` shortly after each release; a `.vsix` downloaded before that has none (see INSTALL.md#macos).
- If lupomikti's extension isn't installed, show a one-time prompt linking to it (highlighting comes from there). Until it's on the Marketplace, link to their `.vsix` release.
- Commands: `XXMI: Restart server`.
- Semantic tokens: declare `semanticTokenScopes` mapping our token types to the TextMate scopes their grammar already uses (read `source.migoto` in their tmLanguage and pick the matching scopes), so themes color resolved symbols the same way as plain highlighting.
- Publish to both VS Code Marketplace and Open VSX (for VSCodium users).

### As built (M3)

`packages/vscode` (`xxmi-lang.xxmi-lang`, `.vsix` from `pnpm --filter ./packages/vscode run package`):

- **Language:** declares the language `migoto` with the same extensions as lupomikti's extension (`.ini`, `.3dm`, `.migoto`) but no grammar, so it works on its own and merges with theirs. It prompts once to install their extension if it's missing.
- **Server:** the bundled `xxmi` binary for the current platform, run as `xxmi lsp --stdio`. `xxmi.lsp.path` runs another executable (the `xxmi` binary or a standalone `xxmi-lsp`) with `--stdio`.
- **Settings and commands:** `xxmi.rules`, `xxmi.lsp.path`, `xxmi.lsp.preferPath`, `xxmi.requirePackage`, and the command `XXMI: Restart server`. `xxmi.profile` (planned, not built), `xxmi.packagePath` and semantic tokens come with later milestones.
  - `xxmi.lsp.preferPath` (default off): run `xxmi-lsp` from PATH when it's found, otherwise the bundled server. `xxmi.lsp.path`, when set, still wins.
  - `xxmi.requirePackage` (default off): only report diagnostics for `.ini` files inside a mod package (a folder tree with a `d3dx.ini`). Nothing reads it yet; the server side is a separate PR.
- **Tests:** `pnpm --filter ./packages/vscode test:vscode` starts a real VS Code with the extension and checks diagnostics after an edit, go to definition into a library, cross-file rename and hover (CI runs it under xvfb).
- **Not yet:** publishing to the Marketplace and Open VSX, which needs the publisher accounts.

## Kate

No plugin code needed. Kate's built-in **LSP Client** plugin runs any stdio server.

1. Install lupomikti's `migoto.xml` (their README lists the directories; on Linux `~/.local/share/org.kde.syntax-highlighting/syntax/`, on Flatpak under `~/.var/app/org.kde.kate/data/…`). This gives the `Migoto` highlighting mode.
2. Add to Kate's LSP client user config (Settings → LSP Client → User Server Settings), shipped as `editors/kate/lspclient-settings.json`:

```json
{
  "servers": {
    "migoto": {
      "command": ["xxmi-lsp", "--stdio"],
      "highlightingModeRegex": "^Migoto$"
    }
  }
}
```

3. Turn on semantic highlighting in the LSP Client settings if it's off.

As built: `editors/kate/lspclient-settings.json` (plus `rootIndicationFileNames`: `d3dx.ini`, `xxmi.toml`) and `editors/kate/README.md`. A user has set it up by hand on Linux (CachyOS). On Linux and macOS, `command` needs the full path to `xxmi-lsp`, as the README explains. The Windows and macOS paths are derived from Qt's standard locations and aren't tested on those systems.

Verify the exact key names against current Kate docs when implementing; the shape above follows Kate's documented `servers` / `command` / `highlightingModeRegex` config. Also verify that `.ini` files in mod folders open in `Migoto` mode rather than generic `INI Files`. If they don't, document a per-folder `.kateconfig` or mode override.

Test on Linux (KDE; both the distro Kate package and the Flatpak) and on Windows (Kate from the KDE installer or Microsoft Store). On Windows the syntax directory is `%USERPROFILE%\AppData\Local\org.kde.syntax-highlighting\syntax`, and `command` should be `["xxmi-lsp.exe", "--stdio"]` or a full path if it isn't on PATH. Kate on macOS works the same way but is lower priority.

### Upstream highlighting PRs

Highlighting fixes are filed as an issue in `lupomikti/migoto-vscode` (their CONTRIBUTING.md asks for that first), then one PR per repo from the org forks.

- `->` property access on every operand (built-in resources, shaders, pools, longer expressions, namespaced names, `$var` arguments):
  - Issue: https://github.com/lupomikti/migoto-vscode/issues/1
  - PR for VS Code, Sublime and Kate grammars: https://github.com/lupomikti/3dmigoto-ini-extensions/pull/1 (closed: upstream fixed these cases itself)
  - PR for the regenerated VS Code grammar: https://github.com/lupomikti/migoto-vscode/pull/2 (closed, same reason)
  - The `vscode-ext` submodule pointer is left to their usual "submod: update submodules" commit.
- How it was tested, each with the editor's own engine and a sample file covering every form:
  - VS Code: vscode-textmate with oniguruma, then the same result read back from a real VS Code through `_workbench.captureSyntaxTokens`.
  - Kate: `ksyntaxhighlighter6` (KSyntaxHighlighting 6) in Docker; also checks the XML for "cannot find context" warnings.
  - Sublime: Sublime HQ's `st_syntax_tests` with a `syntax_test_*.ini` file.
  - Regression: old vs new grammar over the ZZMI package and the fixtures; no line may lose colour.
- Until a PR is merged, point users at the PR branch in the org fork.
- Open reports, none merged yet:
  - `lupomikti/migoto-vscode#3`, with PRs #4–#8.
  - `lupomikti/3dmigoto-ini-extensions#2`, with PRs #4–#8.
  - `lupomikti/3dmigoto-ini-extensions#3` (Kate load errors), with PR #9. The pinned `migoto.xml` at `32e1c86` loads in KSyntaxHighlighting 6.13 but logs load errors, and highlights less than `778c400` in `[Key…]` sections, ShaderRegex `Pattern` bodies and arithmetic.

### Kate syntax updates (PRs to lupomikti)

Their `migoto.xml` needs to keep up with the XXMI dialect (the same constructs as the tree-sitter gaps: bitwise and shift operators, `store`, pools and `[*]` wildcards, `local`, `->` member access, `Region(...)`, plus anything new the spec extractor finds).

- Source of the keyword and operator lists: `spec/generated/*.json`. Add a small script (`editors/kate/scripts/diff-kate-keywords.ts`) that compares their XML's keyword lists against the spec and prints what's missing. It's reused for every future update.
- Follow their repo's conventions: edit `kate-plugin/syntaxes/migoto.xml` (it's hand-written XML, not generated from their TOML), bump its `version` attribute, and test in Kate with their README's install steps plus a sample file covering every new construct (include that sample in the PR).
- One PR per logical change (e.g. "XXMI operators", "Pool syntax"), small and easy to review, with before/after screenshots.
- Until a PR is merged, `editors/kate/README.md` tells users where to get the patched XML (the PR branch), so they aren't blocked on review.

## Neovim

Neovim 0.11+ config ships under `editors/neovim/`. `lsp/xxmi.lua` starts `xxmi-lsp --stdio` for `dosini` and `ini` files, with `d3dx.ini` and `xxmi.toml` as root markers. `plugin/xxmi.lua` calls `vim.lsp.enable("xxmi")`. Install steps are in [INSTALL.md](../INSTALL.md#neovim). It's untested so far.

## Helix

`editors/helix/languages.toml` defines `[language-server.xxmi]` (`xxmi-lsp --stdio`) and adds it to Helix's built-in `ini` language, with roots `d3dx.ini` and `xxmi.toml`. There is no `migoto` language and no grammar, so highlighting stays Helix's INI one. It's a snippet to merge by hand, not an installer entry: the recommended place is `.helix/languages.toml` in the mods folder, so only that folder's `.ini` files use the server. Steps are in [editors/helix/README.md](../editors/helix/README.md). It's untested so far.

## Sublime Text

`editors/sublime/LSP.sublime-settings` is a `"clients"` snippet for the LSP package with selector `source.migoto`, the scope of lupomikti's `Migoto.sublime-syntax` (so that syntax package is required). It's merged by hand into `Packages/User/LSP.sublime-settings`, not installed. Steps are in [editors/sublime/README.md](../editors/sublime/README.md). It's untested so far.

## HLSL syntax for Kate (`editors/kate/hlsl.xml`)

Kate currently falls back to the wrong highlighter for HLSL files. Deliverable: a KSyntaxHighlighting definition.

- Extensions: `*.hlsl;*.hlsli;*.fx;*.fxh`, plus 3DMigoto replacement shaders `*_replace.txt` if that doesn't clash with other definitions. Use a low priority, or document manual mode selection if it does.
- Cover: SM5 keywords, types (`float4x4`, `Texture2D<float4>`, `RWStructuredBuffer<T>`, `SamplerState`, `cbuffer`), semantics (`: SV_Position`, `: TEXCOORD0`), `register(t0)`, intrinsics list, preprocessor, attributes (`[numthreads(…)]`, `[unroll]`). 3DMigoto decompiled shaders use generated names like `r0.xyzw` and `cb0[12]`; make swizzles readable.
- Base it on KSyntaxHighlighting's existing C-family definitions to inherit comment and number handling.
- Test with every `.hlsl`/`.hlsli` in ZZMI-Package (`Core/ZZMI/Shaders`, `Libraries/TTLib/Shaders`, `HP bar/*.hlsl`).
- Once it's solid, offer it to lupomikti's `kate-plugin/syntaxes/` (they already host a helper syntax there, `pcre2.xml`), and/or propose it to KDE's syntax-highlighting repository so everyone gets it without manual install.

Out of scope: HLSL diagnostics. If needed later, evaluate existing HLSL language servers, but note that 3DMigoto compiles with fxc (SM5, `d3dcompiler_47`), and DXC-based validators will report false errors.
