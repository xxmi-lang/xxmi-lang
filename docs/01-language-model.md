# 01 — Language model

This doc covers how we know what the language is (the spec), how we parse it (tree-sitter-migoto), and what we build from the parse tree (symbols, namespaces, the workspace index, the library catalog).

## 1. Spec extraction

### Why extract

The DLL defines the language, and XXMI keeps extending it: `store`, pools, bitwise and shift operators, math functions (`sin(…)`, `saturate(…)`, …), `locked` globals, `->` member access, `Region(...)`. (`local` is older: vanilla 3DMigoto already has it.) A hand-written keyword list will drift. `rust/crates/xxmi-spec-extractor` reads the C++ source and writes `spec/generated/*.json`. A CI job reruns it against the latest XXMI-Libs-Package `master` and opens a PR when the output changes.

### Sources

Line numbers are from `master` as of 2026-09-29 and will move. The extractor must locate these by symbol name, not by line.

| What | Where in the DLL | Notes |
|---|---|---|
| Command-list section prefixes | `IniHandler.cpp`, `static Section CommandListSections[]` | `{name, prefix}` pairs: TextureOverride, CommandList, Constants, Present, ShaderOverride, CustomShader, ShaderRegex, BuiltInCommandList, BuiltInCustomShader, Clear* |
| Regular section prefixes | `IniHandler.cpp`, `static Section RegularSections[]` | Pool, Resource, Key, Include, Preset, Hunting, Logging, System, Input, Device, Rendering, Loader, Profile, … |
| Lines allowed without `=` | `IniHandler.cpp`, `AllowLinesWithoutEquals[]` | Plus all command-list sections (for if/else/endif) |
| Duplicate-key whitelist | `IniHandler.cpp`, `whitelisted_duplicate_key()` | `key` and `back` in `[Key*]`; anything in `[Include]` |
| Per-section keys | `IniHandler.cpp`, the `Parse*Section`/`Get*` functions that read keys (e.g. resource `type`, `format`, `filename`, `data`, `stride`, `array`; key `key`, `type`, `condition`, …) | Harder to extract mechanically. Extract calls like `GetIniString(section, L"format", …)` / `GetIniInt`/`GetIniEnum`… with a regex over call sites, grouped by the enclosing parse function |
| General commands | `CommandList.cpp`, `ParseCommandListGeneralCommands()` | `checktextureoverride`, `handling`, `store`, `run`, draw commands, … Collect `!wcscmp(key, L"…")` comparisons; blocks that compare only `val` (`snapshotinitialtextures`, `restoreinitialtextures`) are commands too, marked `"form": "value"` and not offered or accepted as keys |
| Draw commands | `CommandList.cpp`, `ParseDrawCommand()` / `ParseDrawCommandArgs()` | Name and arguments |
| Flow control | `CommandList.cpp`, `ParseIfCommand` / `ParseElseIfCommand` / `ParseElseCommand` / `ParseEndIfCommand` | |
| Operators | `CommandList.cpp`, `static const wchar_t *operator_tokens[]` | Includes `<<`, `>>`, `**`, `//`, `&&`, `\|\|`, … Also read the precedence table the tokenizer uses |
| `local` declarations | `CommandList.cpp`, the `line.compare(0, 5, L"local")` branch | |
| Resource and shader member access | `CommandList.cpp`, the `members[]` tables in `ResourceCopyTarget::ParseTargetMember` (e.g. `ResourceFoo->HashRegion($offset, $size)`, `->Region(...)`) and `ShaderTarget::ParseTargetMember` (`ps->cb_first_slot`, `ps->srv_slot_count`) | Both land in `resourceMembers`, told apart by `target` (`resource` or `shader`); neither function exists in vanilla, so the baseline skips them without a warning |
| Pool semantics | `IniHandler.cpp`, Pool section parsing (around the `lower_bound(L"Pool")` loop) | Index types, persistence ("ring" only), wildcard `[*]` |
| Enums (formats, types, usage flags, shader stages, slots) | DirectX11 headers and the enum tables used by `GetIniEnum*` | DXGI formats may be easier to take from a static list |

### How the extractor finds things (M1)

`xxmi-spec-extractor` reads `DirectX11/*.{cpp,h}` plus the root `util.h`. It strips comments (string-aware, so `L"//"` survives), then finds tables and functions by name:

- **Section tables and key lists:** `{L"Name", bool}` arrays; `wchar_t *XIniKeys[]` whitelists, expanding same-file `#define` macros such as `TEXTURE_OVERRIDE_FUZZY_MATCHES`.
- **Keys and their types:** `GetIni*(section, L"key", …)` call sites, typed by the getter (`GetIniInt` → `int`, `GetIniEnumClass(…, XNames)` → `enum:XNames`, a string by the parser it is handed to, see [Value types](#value-types)). Calls with a literal section name (`GetIniBool(L"Logging", …)`, `RegisterIniKeyBinding(L"Hunting", …)`) are collected from every file. Calls with a variable section are attributed through `SECTION_KEY_SOURCES` in `rust/crates/xxmi-spec-extractor/src/sections.rs`, the one hand-kept map from section to parser function. For command-list sections, only whitelisted keys count as keys; everything else is a command.
- **Commands:** literal comparisons on the key, value or line (`!wcscmp(key, L"…")` is exact, `wcsncmp` / `.compare(0, n, …)` is a prefix match) in the dispatch functions, plus `ParseDrawCommandArgs(…, indirect, nargs, …)` for the draw arguments (see [Arguments](#arguments)).
- **Operators:** `operator_tokens[]`, plus precedence from the order of the `transform_operators_recursive(&tree, <group>, …, right_assoc, unary)` calls, and `DEFINE_OPERATOR(name, "pattern", …)` for each group member. Identifier patterns in `unary_operators` are the math functions.
- **Enums:** every `EnumName_t<…> XNames[]` table, plus `DXGIFormats[]` from `util.h`.

A missing anchor makes extraction exit 3 and name what's missing, instead of silently shrinking the spec. `xxmi: true` is not hand-marked. The extractor runs a second, lenient extraction over vanilla 3DMigoto (`bo3b/3Dmigoto`) and flags every entry vanilla lacks, matching names case-insensitively. Where the two DLLs differ in shape, the extractor accepts both: XXMI's `ParseResourceSection` vs. vanilla's `ParseResourceSections`, and `line.compare(0, 5, L"local")` vs. `name.compare(0, 6, L"local ")`. An integration test pins known vanilla features (`run`, `if`, `local`, `global`, Resource `type`/`format`, …) to `xxmi: false`, so an anchor mismatch in the baseline can't quietly mark them XXMI-only.

`gimi: false` marks what the GIMI DLL lacks. Most Genshin players can't use the XXMI DLL (anti-cheat) and run the GIMI DLL, which is XXMI-Libs-Package at tag `v0.1.0` (vanilla GIMI DLL code). With `GIMI_DLL_SRC` set, the extractor runs the same lenient extraction over that checkout and flags every entry it lacks; the field is omitted when the entry is present, and absent entirely when no GIMI source is given. Entries only the `v0.1.0` tree has (removed since, such as the 3D Vision keys) are not added to the spec; the extractor lists them on stderr. Overlay-only (`manual`) entries are never stamped, so they count as present in the GIMI DLL. The extractor does not model the `resource_copy`, `filter` and `pool` command forms as commands, so they carry no flag. Core exposes the flag as `Meta::gimi` (default `true`).

Known limits: keys the DLL builds at runtime (`blend[0]`…`mask[7]`, via `swprintf`) have `valueType: "unknown"`; overlays may supply a type. XXMI no longer reads any `[Stereo]` or `[ConvergenceMap]` keys (vanilla did), so those sections have none.

### Value types

A key's `valueType` is the DLL getter's type (`int`, `float`, `bool`, `hash`, `hex`, `bool-or-int`, `enum`, `key-binding`, `string`). A getter that returns a string says nothing about its content, so the extractor looks up the parser that takes the string next, in `VALUE_PARSERS` (`rust/crates/xxmi-spec-extractor/src/value_types.rs`):

| Parser | `valueType` | Value |
|---|---|---|
| `ParseFormatString` | `enum:DXGIFormats` | A DXGI format name or number |
| `parse_fuzzy_numeric_match_expression` | `int-expr` | An optional comparison operator, then a number or a resource field with an optional multiplier and divisor: `>= 4`, `res_width / 2` |
| `parse_masked_flags_field` | `flags:<Table>` | Names with optional `+`/`-` signs (`+write -read`), or a hex value with an optional mask (`0x20 / 0x28`) |
| `parse_enum_option_string` | `flags:<Table>` | Space-separated names |
| `swscanf_s` | `int-list` for `%d,%d,…`, `hex` for `%08lx` | Comma-separated integers, or one hex number |
| `lookup_enum_val` | `enum` | One name. The table is not given, because the caller decides what an unknown name means |
| `RegisterKeyBinding` | `key-binding` | A key combination |

`enum:<Table>` is one name of a table in `enums.json`, and XM105 reports any other value. `flags:<Table>` lists names of such a table and is not checked by XM105, since `match_*_flags` take signs and masks too; XM116 checks those keys, each against its own table; it is plain `flags` when the parser isn't given a `*Names` table. A string with no known parser stays `string`: paths, names, and values with a format of their own (`data`, `stencil_front`).

The grammar accepts any well-formed value; whether the DLL can use it is for the rules to say. In `match_*_flags` the DLL rejects the whole value over one flag of another key, an unknown or repeated flag, or a tab or double space between flags (XM116). Of an `int-list` it keeps the numbers before the first character that `%d,%d,…` can't read, so `0x10` gives 0 and `1.5` gives 1 (XM117). Only `iteration` also ends its list at a number below 1.

### Arguments

What a command takes after its `=` is data too, in the `arguments` of its entry in `commands.json`, and XM108 checks all of it with one rule. The extractor derives the arguments of the draw and dispatch commands, `store` and the expression functions. The DLL reads every other command in a way of its own, so `spec/overlay/arguments.toml` holds those by hand, each with its `source` in the DLL. The same fields describe the value of a `->member` target (`[members.<name>.value]`) and what can be assigned to a resource or filter (`[assignments.<target>]`).

| Field | Meaning |
|---|---|
| `syntax` | How the DLL splits the value: `commas` (every comma, also inside brackets), `outer_commas`, `spaces` (every single space, any order), `options` (words, the first one that is no option is the argument), `words` (words, one of them is the argument), `prefixed` (options, then the rest as one argument) or `whole` |
| `kinds` | What each argument must be, in order: `expression`, `target` (a resource, slot or pool element), `variable` (one the command writes), `number` (a plain one), `option`, `section` or `format` (a DXGI format) |
| `required` | How many of `kinds` must be given, when not all |
| `options` | Words allowed besides the command's `values`; `enum:<Table>` stands for all names of a table |
| `sections` | Prefixes a `section` argument can have; any if absent |
| `onlyWithRef` | Options the DLL takes only next to `ref` |
| `ignoresOthers` | The DLL accepts any other section name, without effect |

### Output

`spec/generated/` holds five files, written by `pnpm spec:extract` (`XXMI_DLL_SRC` = XXMI-Libs-Package checkout, `MIGOTO_DLL_SRC` = 3Dmigoto checkout, `GIMI_DLL_SRC` = XXMI-Libs-Package at the `v0.1.0` commit pinned in `meta.json`). The types are in `rust/crates/xxmi-core/src/spec.rs`.

```jsonc
// meta.json: no wall-clock timestamp, so the same commits give byte-identical output
{ "extractorVersion": 1,
  "dll":      { "repository": "https://github.com/SpectrumQT/XXMI-Libs-Package", "commit": "…", "commitDate": "…" },
  "baseline": { "repository": "https://github.com/bo3b/3Dmigoto", "commit": "…", "commitDate": "…" },
  "gimi":     { "repository": "https://github.com/SpectrumQT/XXMI-Libs-Package", "commit": "0a029a74…", "commitDate": "…" } }
// sections.json
{ "sections": [ { "name": "Resource", "prefix": true, "kind": "regular",
    "allowsBareLines": false, "allowsDuplicateKeys": false,
    "keys": [ { "name": "type", "valueType": "enum:CustomResourceTypeNames",
                "source": "IniHandler.cpp:ParseResourceSection", "xxmi": false } ],
    "dynamicKeys": [], "source": "IniHandler.cpp:RegularSections", "xxmi": false } ] }
// commands.json: commands (kind general|draw|flow|declaration|prefix), resourceMembers (resource and shader targets), functions
{ "commands": [ { "name": "store", "kind": "general", "match": "exact", "values": [],
                  "source": "CommandList.cpp:ParseCommandListGeneralCommands", "xxmi": true } ],
  "resourceMembers": [ { "name": "region", "target": "resource", "args": ["unsigned", "unsigned"], … } ],
  "functions": [ { "name": "saturate", … } ] }
// operators.json: tokens, and precedence levels (0 binds tightest)
// enums.json: every EnumName_t table plus DXGIFormats
```

`spec/overlay/*.toml` adds what extraction can't provide: human docs, examples, better value/arg types, deprecation notes, and "since XXMI version". The build (`rust/crates/xxmi-spec-extractor/src/load.rs`) deep-merges the overlays over the generated spec, in file-name order. Tables address entries by name, case-insensitively:

```toml
[commands.store]              # also [members.<name>], [functions.<name>], [enums.<name>]
doc = "…"
example = """…"""
[sections.Resource.keys.type]
doc = "…"
valueType = "enum:CustomResourceTypeNames"   # keys may override valueType; members may set args
[operators."<<"]
doc = "…"
```

An overlay entry for a name the generated spec doesn't have is an error, unless it has `source = "manual"` plus a `note` saying why; it's then added (manual members also need `target`). Overlays can't set `xxmi` or `source` on generated entries, and an unknown field is an error, so typos surface.

### Dialects

`meta.json` records the DLL commit. Profiles may pin a minimum DLL version. Anything from the XXMI fork and not in vanilla 3DMigoto gets `"xxmi": true`, so hover can say "XXMI-only".

DLL 1.3.2 renamed `snapshotoriginaltextures` / `restoreoriginaltextures` to `snapshotinitialtextures` / `restoreinitialtextures`, and replaced `->MatchTextures(...)`, `->GetMatchFormat` and the `match_*` keys of `[Resource]` with `[Filter…]` sections (`match_format`, `match_dhash`, `match_confidence`), `ps-t[FilterX] = ResourceY` slot filters and `->HammingDistance(FilterX)`. The bundled spec is XXMI-Libs-Package `9c6b40d5` (v1.3.4+7, 2026-11-25); 1.3.3 changed `run = RestoreInitialTextures` to run in the pre list instead of post (CommandList.cpp:1343), and 1.3.4 removes the `storage_directory` key (XM102) and makes `unbuffered`, `force_cpu_affinity` and `export_shaders` booleans. Overlay entries for names a DLL version lacks are skipped with a warning when the MCP server builds that version's spec, so the older names keep their generated entries and lose only their overlay docs; the bundled load stays strict.

## 2. Parser: tree-sitter-migoto

Use **our fork** of lupomikti's grammar (`lupomikti/tree-sitter-migoto`, MIT, v0.9.4 as of 2026-10-19) through the `tree-sitter` Rust crate. The C sources are vendored in `rust/crates/tree-sitter-migoto`.

Fork policy:

- Keep the fork as a normal GitHub fork (so the relationship is visible), under the project's org. Keep MIT and lupomikti's copyright notice; add ours for our changes.
- The fork remains our parser. General DLL syntax fixes may be offered upstream as small PRs. The fork should stay easy for lupomikti to pull from if they choose: small commits, each with a `test/corpus/` case, no reformatting of unrelated grammar code.
- Periodically merge upstream `main` into the fork (a monthly CI job opens a PR in the fork when upstream has new commits). Resolve conflicts in favor of upstream's structure, then re-apply our fixes.
- Keep node names compatible with upstream where possible, so their highlight and other queries keep working on our fork.
- Vendor the fork's C sources with `pnpm grammar:update`, and pin the commit in `rust/crates/tree-sitter-migoto/SOURCE.md`.
- **DLL 1.3.1 syntax** (the fork keeps parsing these 1.3.1 names for per-version specs; fork branch `xxmi-dll-1.3.1-syntax`, commit `5d78a72`): `run = snapshotoriginaltextures` / `restoreoriginaltextures` parse as a `run_instruction` holding a `run_instruction_key_value` (no section reference), `ps->MatchTextures(ResourceX) = ResourceY` is an `assignment_statement` with a `shader_identifier` target, and member-call arguments accept `hex_integer` (`0x` plus 1-16 hex digits). The model needs no special case: resources inside `MatchTextures(...)` lower as ordinary `custom_resource` references. With the current spec, XM108 reports all of these names (`fixtures/xxmi-1.3.1/renamed.ini`); with a 1.3.1 spec they stay clean. Fixtures: `fixtures/xxmi-1.3.1/`.
- **DLL 1.3.2 syntax** (fork commit `e0df4ec` on branch `xxmi`): `run = snapshotinitialtextures` / `restoreinitialtextures` parse like the original-texture names. `[Filter…]` is a `setting_section` (its keys are ordinary settings). A `FilterX` reference is a `filter` node (`filter_prefix` plus `section_identifier`) wherever a resource operand goes: filter assignments (`FilterA = ref FilterB`, `= null`), `@FilterX`, `FilterX->format` and arguments such as `->HammingDistance(FilterX)`. In `ps-t[FilterX]` it is the `index_expression` of a `slot_expression`. The scanner leaves `filter_index` a plain setting key. The spec decides which names a DLL version accepts. Fixture: `fixtures/rules/XM001/good.ini`.
- **Names at end of file and single-segment names** (fork commit `2a366ae` on branch `xxmi`, issue #20): a `run = CommandList\Name` value parses with or without a namespace, and the last line of a file needs no trailing newline. The DLL looks the whole value up as a section name (`CommandList.cpp` `FindExplicitCommandListSection`), so an unknown `CommandList\Name` is an XM201 unresolved reference, not a syntax error. Fixtures: `fixtures/rules/XM001/good.ini`, `fixtures/rules/XM201/bad.ini`.
- **Numeric literals and index expressions** (fork commit `b841987` on branch `numeric-literals-and-indexes`, `XXMI-CHANGES.md` entries 13 and 14): a `numeric_constant` may be `0x`/`0X` hex (integers and hex floats, as `wcstof` reads them) or a lowercase `0b` followed by 1 to 64 binary digits (`ParseFloatToken`, `ParseBinaryLiterals`); `0B11`, `0b2`, `0xG` and a 65th digit stay syntax errors. A pool index and each bound of a pool range may be any expression (`PoolFoo[$a * $b + $lod]`, `$PoolFoo[$i + 0] = …`; `ParseTargetPool`, `ParseRangeBounds`). A one-term index keeps its bare node, a longer one is a `binary_expression` or similar inside the `index_expression`, so the model still sees every variable in it. A `ps-t[...]` slot index is any expression too, an index can read a member (`PoolFoo[ps-t0->Width]`; `ParseTargetSlotExpression`, entries 38 and 39), and a resource or slot can stand there alone (`ps-t[ps-t0]`, entry 43). The index of a pool with `pool_index_type = static` has to be a plain number, which XM108 checks. Fixtures: `fixtures/xxmi-dialect/hex-literals.ini`, `binary-literals.ini`, `numeric-literals-rejected.ini`, `index-expressions.ini`, `fixtures/index-variables/undeclared.ini`.
- **DLL 1.3.4 syntax** (fork branch `xxmi`, `XXMI-CHANGES.md` entries 16–24): any number of declaration flags; `preset = Foo` in command lists (the value stays one `section_identifier`, with no `Preset` prefix or namespace split); decimals with an exponent or a bare point (`1e3`, `1.`), and `infinity`; semantic names and layout overrides as assignment targets (`vb0`..`vb31` with `ElementFormat` / `ElementOffset`); hyphens in `$Pool` names and in the first namespace segment, and spaces in the first namespace segment; spaces in `[Include]` directory and glob values; `Replace` sections under a `Pattern`-prefixed `ShaderRegex` name. Known limits: a repeated flag (`global global`) is not modeled; a bare name that is no HLSL semantic must be quoted as a member argument; a space outside the first namespace segment still ends a `$Pool` variable (`$Pool Foo[$i]` is an error).
- **Signed flags, comma lists, file names and one-character namespaces** (fork branch `dll-setting-values`, `XXMI-CHANGES.md` entries 25–32): `match_cpu_access_flags = +write -read` reads as one `fixed_value` per flag, sign included. Only `match_bind_flags`, `match_cpu_access_flags` and `match_misc_flags` take a sign, with a space between flags (`parse_masked_flags_field`). The grammar knows one list of flag names for the three keys, and XM116 checks each flag against the table of its key. `iteration = 1,2,3` holds one `numeric_constant` per number. Only `iteration` and `filter_refresh_rate` take such a list, up to 10 integers (`filter_refresh_rate` also zero and negative ones, entry 41); a space before a comma, an empty item, a hex number or a fraction is a syntax error, because the DLL stops reading there (`swscanf_s`). Keys that name a file or folder (`filename`, `vs` to `cs` of `[CustomShader*]`, the `[Include]` paths, `proxy_d3d11`, `override_directory`, `cache_directory`, `target`, `module`, `loader`, `launch`) take any name (`body-shared`, `01 face (copy)`, `$eyes`), and `launch` a URL too, as a `file_key_value` or `path_key_value`. `namespace = A` is valid, since `ParseIniPreamble` checks no length. In a key section, the lists (variables, ini params, `transition`, `transition_type`, their `release_` forms, `condition`, `run`) may end in a comma, which adds no step to a cycle, and any item may be blank (`$x = 0,,1`, `$x = ,`): a step that leaves the variable as it is, or runs nothing for `run` (`KeyOverrideCycleParam`, `Override.cpp`). The grammar takes a list whatever the `type`, and in a preset too; XM001, XM109 or XM105 reports it where the section is no cycle. A syntax error ends with its line, so the next line is still read. Known limits: `;` starts a comment after a name, although the DLL keeps it (XM115 reports it). Fixtures: `fixtures/xxmi-dialect/setting-lists.ini`, `setting-lists-rejected.ini`, `signed-flags-rejected.ini`, `setting-values-rejected.ini`, `glued-flags.ini`, `spaced-flags.ini`, `file-names.ini`, `file-names-rejected.ini`, `one-character-namespace.ini`, `key-cycle-lists.ini`, `key-lists-rejected.ini`, `draw-arguments.ini`, `draw-arguments-rejected.ini`.
- **Command arguments** (fork branch `dll-setting-values`, `XXMI-CHANGES.md` entries 33–37): the offset of an indirect draw is any expression (`ParseDrawCommandArgs`), a command list takes the resource copy options (`CommandListA = copy CommandListB`, `ParseCopyCommandListCommand`), `drawauto` takes any value, a command list or custom shader name can hold a comma (`run = CommandListA,B` for `[CommandListA,B]`, `FindExplicitCommandListSection`), and an element format can be a number (`parse_layout_operation`). Known limit: the grammar reads `run = CommandListA,B` in any key section as a list, so `line_issues.rs` and XM001 judge it by the section's `type`. `ps-u` and `cs-u` take up to three digits (entry 42), and XM108 reports a slot past `ps-u63`. Fixtures: `fixtures/arguments/`.
- **Current setup (M0):** the fork's C sources are vendored in `rust/crates/tree-sitter-migoto` (`src/parser.c`, `src/scanner.c`), with `SOURCE.md` recording the fork commit. Refresh them with `XXMI_GRAMMAR_SRC=<fork> pnpm grammar:update`. The fork's own CI (`xxmi-ci.yml`) runs `tree-sitter test --wasm` and checks that `src/` is regenerated; `upstream-sync.yml` is the monthly merge job.

### Known dialect gaps (measured 2026-09-30, fixed in M0)

Parsing all 19 `.ini` files in ZZMI-Package with upstream v0.9.3 gave 15 clean and 4 with ERROR nodes. The original notes (the "Suspected" column) listed several candidate constructs per file; bisecting narrowed each file to one cause, and for `Matches.ini` the cause was something else entirely. All four are fixed in the fork (`XXMI-CHANGES.md` entries 1–4, each with a `test/corpus/xxmi.txt` case), and all 19 files now parse without ERROR or MISSING nodes.

| File | Suspected | Actual cause | DLL source | Fork fix |
|---|---|---|---|---|
| `Core/ZZMI/Libraries/HP bar/hp.ini` | `store = $x, Resource.UAV, 7`, `>>`, `&` | The external scanner read `Resource.UAV,` (with the comma) as the resource name. `>>` and `&` were fine | `CommandArgumentReader::GetTokenInternal` stops tokens at `,` | `,` ends a custom resource identifier (`src/scanner.c`) |
| `Core/ZZMI/Libraries/SlotFix/Matches.ini` | multi-segment `namespace` | `_resource_format` was `/DXGI_FORMAT_.+/`, eating `)`/`\|\|` to the end of the line. The namespace was fine | `tokenise()` → `FindIdentifierTokenEnd` (`[a-z0-9_]`) | `DXGI_FORMAT_[a-z0-9_]+`, same for `D3D11_BIND_` |
| `Core/ZZMI/Libraries/SlotFix/SlotFix.ini` | `$Poolt[*] = …` | `Poolt = null`: a pool without an index. The wildcard was fine | `ResourceCopyTarget::ParseTargetPool` (no index → whole pool) | bare pool is a resource operand (also fixes `PoolFoo->Size`) |
| `Core/ZZMI/Libraries/TTLib/UIPlacement.ini` | `->Offset`, `->Region`, `ref PoolX[$slot]` | only `copy vb0->Region(...)`: a member suffix on a copy source | `ResourceCopyTarget::ParseTarget` → `ParseTargetMember` | `resource_usage_expression` accepts `property_access_expression` |

Minimal license-clean reproductions live in `fixtures/parser/xxmi-dialect/`.

Upstream 0.9.4 (merged into the fork 2026-10-19) fixed all four on its own; the fork keeps only an alias so a bare pool is still a `resource_pool` node, which the model reads as a pool reference. The fork also adds slot expressions and slot/pool ranges (`ps-t[$i]`, `ps-t[$a:$b]`, `PoolFoo[$a:$b]`; `ResourceCopyTarget::ParseTargetSlotExpression` and `ParseRangeBounds`, XXMI-Libs-Package PR #55) as `XXMI-CHANGES.md` entry 5 (`fixtures/parser/xxmi-dialect/slot-pool-ranges.ini`).

### Error recovery

tree-sitter's recovery is heuristic. Most errors stay local, but some swallow the rest of the file: parsing a whole file, an unclosed `(` in `$y = ($x + 1` becomes one ERROR node that also covers every later section (`fixtures/parser/errors/unclosed-paren.ini`).

Lowering avoids this (M2). `scan.rs` (`scan_ini`) finds sections exactly the way the DLL's `ParseIniStream` does (a trimmed line starting with `[` is a header, `;` comments only at the start of a line, `key = value` split at the first `=`). Each section, and the preamble, is then parsed on its own (`document.rs` parses the section's text slice), keeping absolute positions. A syntax error can't cross a section boundary, which also matches the DLL, which parses sections independently.

The `.Pattern`, `.Pattern….Replace` and `.InsertDeclarations` sections of a `[ShaderRegex…]` hold text (`ParseShaderRegexSections`), so nothing reads their lines. Any other suffix after a `.` is treated the same way, and XM101 reports it, since the DLL then disables the whole group. Fixture: `fixtures/xxmi-dialect/shader-regex-text.ini`.

Within a section, an error can still run on over the next lines or show up only there. The DLL reads each line on its own, so `line_issues.rs` parses the lines of a section with an error one by one, below its header, and keeps the errors of the lines that can't be read alone (`fixtures/xxmi-dialect/line-errors.ini`). A line that the section's tree already holds as one statement without an error is not parsed again, which keeps an edit in a large section fast.

### Parser contract for core

- `parse(text) → Tree` (incremental: `tree.edit` plus reparse on LSP `didChange`).
- Implemented in M0 (`rust/crates/xxmi-core/src/parse.rs`): `new_parser` builds the tree-sitter parser, and `collect_syntax_issues` returns the ERROR/MISSING nodes as `SyntaxIssue`s (outermost ERROR only, plus every MISSING).
- A CST-to-model lowering pass (`model/lower.rs`, `lower_ini`) builds the typed model below and never throws. ERROR and MISSING nodes become `XM001` diagnostics (see `02-diagnostics.md`), and lowering continues with the next section.
- Keep a thin fallback line scanner: section headers plus `key = value` split.

## 3. Semantic model

```ts
interface IniFile { uri; namespace: Namespace; sections: Section[]; encoding: 'utf8'|'utf8bom'|'gbk'|…; }
interface Section { name: string; prefix: SectionKind; localName: string; range; entries: Entry[]; doc?: DocComment; }
type Entry = KeyValue | Command | IfBlock | BareLine | Comment;
interface Symbol { kind: 'section'|'variable'|'pool'|'resource'|'commandlist'|'customshader'|'key'|'preset';
                   qualifiedName: string /* \ns\LocalName */; declaration: Location; scope: 'global'|'local'|'section'; flags: {persist?, global?, locked?}; doc?: DocComment; }
interface Reference { target: string /* as written */; resolved?: Symbol; location: Location; }
```

### Namespace resolution rules

Confirm each rule against `_get_section_namespace`, `_get_section_path` and `_get_namespaced_section_path` in `IniHandler.cpp`. Test each rule with fixtures.

1. A file's namespace is the value of `namespace = …` if present. Several files may share one namespace (ZZMI uses `ZZMIv1` in `main.ini` and `ZZMI` in `SlotFix/Aliases.ini`).
2. Without a declaration, sections are namespaced by the file's path, as the DLL does for included and recursively included files.
3. A section `[CommandListFoo]` in namespace `N` is referenced from other namespaces as `CommandList\N\Foo`. From the same namespace it can be `CommandListFoo`.
4. Section local names may contain dots (`[CommandList.Set.FromAlias]`) and spaces (`[Include HP bar]`). Treat them as opaque after the prefix.
5. Variables: `$name` resolves in the current namespace; `$\N\name` is cross-namespace (`$\TTL\alpha`, `$\SlotFix\Matches\slot`). `local $x` is scoped to the command list.
6. Resource refs: `ref ResourceX`, `Resource\N\X`, `copy`, and `ref … unless_null`.
7. Lookups are case-insensitive, matching `WStringInsensitiveLess`.

### File paths: always Windows semantics

The DLL runs on Windows (or under Wine/Proton on Linux), so paths inside inis follow Windows rules no matter which OS the tooling runs on:

- `\` and `/` are both separators in `include =`, `filename =` and similar keys. Never pass an ini path straight to the OS path APIs; use `rust/crates/xxmi-core/src/paths.rs`, which normalizes them.
- File lookup is **case-insensitive** even on case-sensitive filesystems (Linux, some macOS setups). Resolve by scanning the directory and matching case-insensitively, and cache the listing. If a Linux user's file only matches with a different case, emit a hint, since it works in game but may confuse other tools.
- Paths may contain spaces and non-ASCII characters (`Libraries\HP bar\`, CN folder names); XXMI supports UTF-8 paths.
- Output paths (diagnostics, CLI, MCP) use `/` when shown to users, but edits written back into inis keep the file's existing separator style.
- Line endings: accept CRLF, LF and mixed; preserve per file (see `05-transforms.md`).

### Doc comments

Most library docs are free-form `;` comments (see `main.ini` "Input/Usage" blocks and TTLib's comments above `global` vars). Two layers:

1. **Heuristic (always on):** the contiguous `;` comment block directly above a section header, or above a `global`/`persist` variable line, becomes its doc. A block starting `; Usage:` at file top becomes the file's module doc.
2. **Structured (opt-in convention to propose to ZZMI maintainers):**
   ```ini
   ;; @desc Sets ZZMI texture slots from the given resources.
   ;; @in   Resource\ZZMI\Diffuse   diffuse texture (required)
   ;; @in   Resource\ZZMI\NormalMap (optional)
   ;; @since ZZMI 2.x
   ;; @example
   ;;   Resource\ZZMI\Diffuse = ref ResourceBodyDiffuse
   ;;   run = CommandList\ZZMI\SetTextures
   [CommandListSetTextures]
   ```
   `;;` stays a plain comment to the DLL, so it costs nothing at runtime.

## 4. Workspace index

- **Roots:** the opened folder, plus the **package root**. The package root comes from `xxmi.toml` (`package = "../../"`) or is auto-detected by walking up from the mod to the nearest folder containing `d3dx.ini`. In a typical XXMI install, `ZZMI/Mods/<mod>/` walks up to `ZZMI/`.
- **Includes:** follow `[Include*]` `include`, `include_recursive` and `exclude_recursive` like the DLL does, including the recursive `Mods/` include from `d3dx.ini`. Files are indexed lazily: open files first, then include targets, then the rest in the background.
- **Bundled library snapshot:** each build of `xxmi-core` embeds a pre-built index of the libraries of each game profile that has one (symbols and docs only; see §5). A user with just a mod folder still gets completion and hover for `CommandList\ZZMI\…`. A local package, when found, overrides the snapshot.
- **As built (M2, `rust/crates/xxmi-core/src/workspace/`):**
  - The package root is found by walking up to a folder with `d3dx.ini`; `xxmi.toml` `package =` is not read yet.
  - When a root is found, `d3dx.ini` (namespace `''`) and everything it `include`s are loaded, transitively. `include_recursive` folders (`Mods/`) are **not** bulk-loaded; only the files being linted are, each with the namespace the DLL would give it (its path from the root, `\`-separated).
  - Without a root, targets get path namespaces relative to the lint folder, which keeps them unique within the run.
  - `exclude_recursive` globs from `d3dx.ini` `[Include]` (ZZMI: `DISABLED*`, `desktop.ini`) are matched like `ParseIniFilesRecursive` does: caseless PCRE2 globs against each file and folder name below the package root (`DISABLED*` when there is no package). Linting a folder and the LSP's background index skip matching files. A file opened or linted on its own is still checked, but XM107 doesn't compare it with other files, since the DLL never loads it next to them. Files reached through `include =` are never excluded.
  - Symlinks: each path is its own file (the DLL loads both when both are walked), but an editor buffer applies to every loaded path of the same file on disk, so a library symlinked into `Core/` follows edits to its working copy.
  - Library references then resolve through the snapshot of the package's profile, `snapshots/<id>.json`, built with `pnpm xxmi index <package> --out snapshots/<id>.json --name <id>`. Loaded files under the package’s `Core/` directory that declare a library namespace take precedence over the snapshot. In a standalone mod workspace, the snapshot supplies missing symbols even if a mod declares the same namespace. CI checks every snapshot matches its pinned package commit.
  - Include-derived namespaces use the on-disk spelling and `\`; the DLL keeps the path as written in `include =`. This only matters for explicit references to path namespaces, which libraries don't use (they declare `namespace =`).
- **Invalidation:** file watcher (LSP `workspace/didChangeWatchedFiles`). Re-lower only changed files, then re-resolve references in files that depend on changed symbols.

## 5. Game profiles

As built (`rust/crates/xxmi-core/src/profile/`):

- **Profiles:** `xxmi` (generic: XXMI dialect, no library), `gimi` (GIMI dialect), and `srmi`, `wwmi`, `zzmi`, `himi`, `efmi` (XXMI dialect). Each named game profile has a library snapshot, `snapshots/<id>.json`, pinned to its package commit. `xxmi capabilities --json` lists them.
- **Satan1c ZZMI fork:** Standalone mods can select `zzmi-satan1c` explicitly. Auto mode also selects it when a ZZMI mod references a qualified symbol exported only by the fork. The snapshot follows the package’s active includes at its pinned commit. It maps SlotFix (`SlotFix`, `SlotFix\Matches`, `ZZMI`), TTLib (`TTL`), HP bar (`Healthbar`, `zHealthbar`), ShapeKeys (`ZZMI`), Game (`Game`), Character (`Character`), MergedSkeleton (`MergedSkeleton`), and Offset (`Offset`). ShapeKeys exports commands such as `CommandList\ZZMI\ApplyShapekeys` and `CommandList\ZZMI\SetShapeKeyValue`, along with resources such as `Resource\ZZMI\SKDeltas` and globals such as `$\ZZMI\sk_index`. The fork and upstream share the same installation layout and several namespaces. A local installation supplies its own symbols.
- **Why `gimi` has its own dialect:** many Genshin players can't use the XXMI DLL because of its anti-cheat, so they run the GIMI DLL (XXMI-Libs-Package v0.1.0 is vanilla GIMI code). The latest GIMI-Package still works with it, and some players do run the XXMI DLL.
- **A package** is the folder with `d3dx.ini` nearest above a file, i.e. one MI install. Each package is checked against its own profile's library only. Symbols never resolve across packages in one run, but mods in the same package see each other.
- **Files in no package** ("loose": a mod folder opened on its own) pick a profile one by one, so mods for two games can sit side by side, each with its own library.
- **Which files see each other's names:** one rule (`Workspace::visible_from`) for diagnostics, references and rename. It is mutual: if one file sees another, the other sees it too. The exception is a library symbol: no file declares it, so its references are searched for in every file.
  - The files of one package see each other, and no file outside it.
  - Loose files for the same game see each other. Two profiles are one game when they are for the same MI: a `zzmi` and a `zzmi-satan1c` mod share names, but each is checked against its own library.
  - An undecided loose file (see below) and all other loose files see each other.
  - Loose files for different games don't see each other.
- **Which profile a package uses**, first match wins:
  1. `--mi-package <id>` (CLI) or the `xxmi.miPackage` editor setting, unless it is `auto`.
  2. `profile = "<id>"` in the `xxmi.toml` at or above the package root.
  3. A package folder named after one of the six MI ids (`gimi`, `srmi`, `wwmi`, `zzmi`, `himi`, `efmi`; case-insensitive), or one holding `Core/<MI>/`.
  4. References to a library namespace that only one base profile's snapshot declares.
  5. `xxmi`. A loose file with no reference or setting that picks an MI gets no library completion. Only in this case, XM201 accepts a name without a namespace that some bundled library defines that way (`CommandListSkinTexture` in ZZMI's `d3dx_patch.ini`, kept for older mods): the MI can't be known, and it is not an error. A profile chosen by `--mi-package`, the editor setting or `xxmi.toml` (even `xxmi`) decides on its own library.
- **Which profile a loose file uses:** the setting, then the `xxmi.toml` at or above its folder, then the nearest references: its own, then those of the loose files under its folder, then under each folder above that, up to the folder that was opened or linted. The first of these levels that names any game's library decides. If it names several, or no level names one, the file is undecided:
  - If all the other loose files are for one game, the file takes that game too, wherever it was opened from. When they use both a base importer and its fork, it takes the base importer's profile. A shared library in its own workspace folder is checked like the mods that use it.
  - Otherwise the file gets `xxmi`. It sees the names of every game, but the mods of two games still don't see each other's. A name that two games declare is resolved, in an undecided file, to the one loaded first. A rename is refused when any file it edits already sees the new name.

Not implemented: the earlier `spec/profiles/zzmi.toml` sketch (format eras, hash sources, core namespace). The registry holds only id, name, dialect and snapshot.
