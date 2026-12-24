# 02 — Diagnostics

Every rule has a stable ID, a default severity, a description, fixtures, and optionally a quick fix. The LSP, CLI and MCP `lint_ini` all run the same rule engine from `xxmi-core`.

## ID ranges

| Range | Category |
|---|---|
| `XM0xx` | Syntax / parse |
| `XM1xx` | Structure (sections, keys, values) |
| `XM2xx` | References and namespaces |
| `XM3xx` | XXMI / game-profile specific |
| `XM4xx` | Style and readability (meant to be off by default in the CLI; not wired yet, see XM403) |
| `XM5xx` | Format-era / migration hints |

## Initial rule set

Build these in roughly this order. Severity: E = error, W = warning, I = info, H = hint.

| ID | Sev | Rule | Quick fix |
|---|---|---|---|
| XM001 | E | Parse error (tree-sitter ERROR/MISSING node) | — |
| XM002 | W | File isn't valid UTF-8 (likely GBK/Shift-JIS) | Re-save the file as UTF-8 |
| XM003 | W | Preamble line other than `namespace` / `condition` (the DLL ignores it) | Comment out the line |
| XM005 | W | Text after the `]` of a section header (the DLL ignores it) | Remove the text |
| XM006 | W | Section header with no closing `]` | Add the `]` |
| XM101 | E | Unknown section prefix (not in Command-list or Regular sections) or unknown part of a `[ShaderRegex…]` | Replace the misspelt prefix with the nearest one, when only one is that close |
| XM102 | W | Unknown key for this section kind | Suggest nearest key |
| XM103 | E | Bare line (no `=`) in a section that doesn't allow it | Comment out the line |
| XM104 | W | Duplicate key not in the DLL's duplicate whitelist | Remove the later line (the DLL ignores it) |
| XM105 | E | Invalid enum value (resource `type`, `format`, key `type`, …) | Suggest valid values |
| XM106 | E | Unbalanced `if`/`elif`/`else`/`endif` | Insert missing `endif` |
| XM107 | E / W / I | Duplicate section name within the same namespace, graded by what ignoring the duplicate costs | — |
| XM108 | E / W | Missing, skipped, extra, swapped or wrong argument of a command, function or `->member`, or a name the DLL lacks (error); one the DLL ignores (warning) | Correct a misspelt or renamed name |
| XM109 | E | Unknown operator or malformed expression | — |
| XM110 | E / W | Key with no value: the DLL ignores the line (warning), old versions crash on an expression (error) | Comment out the line |
| XM111 | E | `if` / `elif` / `else` / `endif` outside a command list, or in the preamble | — |
| XM112 | W | TextureOverride with no `hash` and no `match_*` key, or with both; ShaderOverride with no `hash` | — |
| XM113 | E / W | Hash value the DLL can't read as hex (error), or reads from a non-canonical form (warning) | — |
| XM114 | I | TextureOverride / ShaderOverride setting written inside an `if` (the DLL reads it unconditionally) | Move it above the `if` when every branch sets it the same |
| XM115 | E / W | `;` comment on an `if`, `elif`, `else` or `endif` line, which the DLL rejects (error), or after a value, which keeps it (warning) | Move the comment above the line |
| XM116 | E | `match_*_flags` value the DLL rejects: a flag of another key, an unknown, repeated or glued flag, a tab or double space | Correct the name or the separator |
| XM117 | E / W | `iteration` the DLL reads no number from (error); integer list it reads only in part (warning) | — |
| XM201 | E | Unresolved `run = CommandList…` or `preset` target | Suggest nearest symbol; offer to create the section |
| XM202 | E | Unresolved resource reference (`ref`, `copy`, `Resource\N\X`) | Suggest nearest |
| XM203 | E (W when namespaced) | Variable used but never declared (`$x` with no `global`/`local`/`persist`/Constants assignment); the DLL drops the line | Rename to a close declared name, else add `global $x` to `[Constants]` |
| XM204 | W | Variable declared but never used | Remove the declaration line |
| XM205 | I | Section defined but never referenced (CommandList, Resource, CustomShader) | — |
| XM206 | E (W for `$\N\var`) | Unresolved namespace in `\N\name` | — |
| XM207 | E | Include target file not found | — |
| XM208 | W | `filename =` points to a missing file | — |
| XM209 | W | Global declared twice in `[Constants]` (the DLL keeps the first) | — |
| XM210 | E | Local redeclared where an earlier local of the same name is visible (the DLL drops the line) | — |
| XM211 | E | `global locked` declared again (the DLL keeps the first, so the new value never applies) | — |
| XM212 | E | Assignment to a `locked` global (the DLL rejects the line) | — |
| XM301 | W | Writing to a `locked` library global (e.g. `$\TTL\default_alpha`) | — |
| XM302 | W | Library API used without its required inputs (from `@in` doc tags) | Insert the input lines |
| XM303 | I | Library call recognized but deprecated for this package version | Rewrite to the replacement |
| XM304 | W | Pool persistence on a non-ring index type (mirrors the DLL warning) | — |
| XM305 | W | `Resource\ZZMI\<Name>` slot filled by a copy instead of `ref`, under the `zzmi` profile | Insert `ref` |
| XM306 | H | `override_byte_stride` differs from the `stride` of the `vb0` resource of the same TextureOverride, under the `zzmi` profile | — |
| XM307 | W | Syntax the GIMI DLL lacks, under the `gimi` profile (hint for d3dx.ini-style settings) | — |
| XM401 | I | Auto-generated or meaningless name (heuristics in `05-transforms.md`) | Rename (LSP rename) |
| XM402 | I | Very long flat command list that repeats a block ≥ N times | Extract CommandList |
| XM403 | H | Flow keyword (`if`, `elif`, `else`, `endif`) that isn't lowercase, or a section type not spelled as in the DLL | Lowercase the keyword; respell the section type |
| XM501 | I | Mod detected as older format era (`position`, …) | "Update the mod to the current format" |
| XM502 | W | Construct known to break after a specific game or package update | Link to recipe |

Messages quote the DLL's own warning text where one exists, so users can match log output to editor output.

### As implemented (M2)

All of XM001, XM002, XM101–XM109 and XM201–XM208 are in `rust/crates/xxmi-core/src/rules/`, each with `fixtures/rules/<id>/{bad,good}` and an `expected.json`. Where the DLL source settled a question, the rule follows it:

- **XM001:** leaves the lines that XM003, XM005, XM006, XM103, XM105, XM108, XM110, XM111, XM116 and XM117 name more precisely to those rules, so a line is never reported twice. A list (`0,1`, `1,`, `0,,1`) in a `[Key…]` section is an error unless the first `type` is `cycle`, and always in `[Preset…]`: `Override::ParseIniSection` reads the whole value as one number, expression or command list, warns and doesn't apply it, while `KeyOverrideCycle::ParseIniSection` splits it. Each value gets one finding, at the first comma; on `$x = …` lines it is XM109's, on `transition_type` lines XM105's. Commas between call arguments and in `key = ,` make no list. In a cycle an item can be blank, but in `condition` and `run` a tab isn't, because `KeyOverrideCycleParam` (`Override.cpp`) skips only spaces there. A tab next to a name in `run` becomes part of the name (an expression skips it), and a comma between call arguments in `condition` ends a step like any other; both are errors. A line is judged on its own, as the DLL reads it: an error never moves to the next line, and an open or stray `if`, `elif`, `else` or `endif` is only XM106's.
- **XM003:** the DLL's `ParseIniPreamble` reads only `namespace` and `condition` (any case) before the first section and warns "Entry outside of section" for every other line, bare lines included. Flow keywords go to XM111.
- **XM005 / XM006:** `ParseIniSectionLine` takes the name up to the first `]`, or the rest of the line when there is none, and ignores whatever follows. A `;` after the `]` is therefore harmless and not reported; other text is (warning), since it can hide a second header such as `[A][B]`.
- **XM101:** the DLL warns "Unknown section type" and never reads the section (`ParseIniSectionLine`, `IniHandler.cpp`). The fix compares each known prefix with the name's leading characters, as the hint does. After a `.`, a `[ShaderRegex…]` name takes only `Pattern`, `InsertDeclarations` and `Pattern….Replace`; with any other part the DLL disables the whole group (`ParseShaderRegexSections`).
- **XM102:** unknown keys in regular sections are checked against the extracted spec. Keys vanilla 3DMigoto reads but XXMI dropped (stereo options, `mode`, …) get a message saying so. `[Profile]` is free-form. In command-list sections, only lines the grammar can't read as a command, resource copy or assignment are flagged (the DLL's "Unrecognised entry"); a misspelt keyword such as `runn` surfaces as XM001 instead.
- **XM103:** reports lines without `=` in sections that don't allow them, with the DLL's "Malformed line" semantics (the line is dropped). A stray `else` or `endif` is XM111's.
- **XM104:** skips global sections in included files, which the DLL lets override the main d3dx.ini. `ParseIniKeyValLine` (`IniHandler.cpp`) inserts only the first value of a key into the section's lookup map, to match `GetPrivateProfileString`, and a command-list section skips its whitelisted keys, so the later line is never read and the fix deletes just that line (its break included; a last line without one takes the preceding break instead).
- **XM107:** follows DLL load order, reporting the later duplicate. Duplicates are only compared among files that see each other (one package, or loose files for the same game; `01-language-model.md` §5). A prefixed section is stored as `Prefix\namespace\Name` (`get_namespaced_section_name`, `ParseIniSectionLine`) and the namespace defaults to the file's path, so two files only collide when they share a `namespace =`. `ParseIniSectionLine` keeps the first and clears the rest. A duplicate in the same file stays a warning. When the first copy is in another file the severity grades what ignoring the duplicate costs: info when it is identical to the first (keys and values equal after collapsing whitespace and lower-casing keys; comment lines don't count); error for a mesh resource (a Resource that a `vb0`-`vb2` or `ib` line binds anywhere in the namespace, `ref` and `copy` forms included, or whose `filename` ends in `.buf` or `.ib`); error for a mesh command list (a CommandList or TextureOverride with a `vb*` or `ib` line, or a TextureOverride with `handling = skip`, `draw` or `drawindexed`); warning for everything else, image resources included. The message names the first copy relative to the duplicate's folder. A severity set in `xxmi.toml` replaces the per-finding one.
- **XM108:** checks each command, expression function, `->member` and flow keyword against the arguments the spec lists for it (`01-language-model.md` §1, Arguments), so a new command needs data and no code. A line gets one finding, for its first mistake, that names the command, the position and what belongs there. Whatever the DLL rejects is an error: too few or too many arguments, a skipped one, two that are swapped, a wrong kind, a wrong separator. What it accepts but ignores is a warning: an unknown option, text after a comma in `ps-t0 = ResourceB, x`, a `->member` where only the slot counts. An omission it fills in (`clear = o0`, `draw = auto`) is fine. The draw commands split at every comma, also inside brackets (`ParseDrawCommandArgs`), so `draw = PoolA[0]->Region($a, 1), 0` has three arguments. A kind that can't be decided from the file alone isn't reported, and an undeclared name is XM201, XM202 or XM203's. A skipped expression (`drawindexed = 0,,0`, `sin()`) crashed the game: `transform_operators_visit` (`CommandList.cpp`) read past the end of an empty expression, in 3DMigoto since 1.3.16 and in XXMI until commit c4e3a449 (1.1.0). The message says so only where the empty text gets that far: an indirect draw without its buffer is just rejected. With an undeclared variable before the skipped argument (`draw = $und,,0`) the DLL stops there, so the message claims no crash. `if ()` and `$x = ()` reach the same bug, and are XM109's (XM001's outside a variable or condition).
- **XM108, names and targets:** a function or `->member` must be in the DLL's tables (`function_tokens`, `ParseTargetMember`); a filter has only `format` and `confidence`, and a line can't set them (`ParseCommandListResourceFilterTargetDirective`). A slot must exist (`ps-t127` and `vs-cb13` are the last ones; `ParseTargetPipelineSlot`), `bb`, `null`, `iniparams` and the cursor targets can only be read, and a `[Filter…]` is no resource (`ParseTarget`). A whole pool can't be set to one resource (`ps-t0 = PoolA`) or to a range of slots (`ps-t[0:3] = PoolA`; `parse_slot_range_operation`), and pools are linked, never copied (`PoolA = copy PoolB`; `parse_pool_copy_operation`). `run` needs a name after its prefix, and `run = …originaltextures` is reported with its current name. The index of a pool with `pool_index_type = static` must be a plain number (`ParseTargetPool`); a pool declared in the library snapshot isn't checked, nor is an index inside a reported one. On a line with more than 32 nested calls (real mods nest two) one warning says so, and its functions, members and pool indexes aren't checked. Known limits: `PoolA = ps-t[0:3]`, `checktextureoverride = PoolA[*]` and `dump = PoolA[*]`, which the DLL rejects, are not reported.
- **XM105:** in a key section with `type = cycle`, `transition_type` and `release_transition_type` are lists with one name per step; each name is checked, and a blank one keeps the default. Outside a cycle, and in a preset, the whole value is one name, so a list is invalid.
- **XM109:** takes over from XM001 for parse errors on expression lines (`if …`, `$x = …`, `local …`). A stray `elif` with a broken condition gets this error besides XM106, because `ParseElseIfCommand` reads the condition before it looks for the `if`.
- **XM110:** the DLL drops a `key =` line with a "No value found" warning, in every section kind. XM105 skips empty values, so this rule owns them. 3DMigoto and XXMI before 0.2.0 passed the empty value on instead, which crashed the game where it is read as an expression (`$x =`, `x =`, `draw =`; see XM108), so those are errors.
- **XM106:** the fix inserts `endif` after the section's last command, indented like its `if`, for each `if` left open. Stray `endif`, `elif` and `else` get no fix, and no other rule reports them or an open `if` as well. The message names the keyword as it is written (`else if`). The inserted line break matches the file's (CRLF stays CRLF).
- **XM111:** `ParseCommandList` only runs on the spec's `commandlist` sections (`TextureOverride`, `CommandList`, `Constants`, `Present`, `ShaderOverride`, `CustomShader`, `ShaderRegex`, `BuiltInCommandList`, `BuiltInCustomShader` and the four `Clear…View` sections), so flow keywords anywhere else, or before the first section, are never parsed. Sections with an unknown prefix are XM101's.
- **XM112:** only `hash` and the resource-description keys (`match_type` … `match_msaa_quality`) let a TextureOverride match; `filter_index`, `match_priority` and the draw-call `match_first_index`-style keys don't, so they don't exempt the section. A section that has a `hash` line, even an unreadable one, is left to XM110 and XM113. A ShaderOverride has no `match_*` path, so one without `hash` is skipped ("Section missing Hash="). Key names are matched exactly, case-insensitively, and only by presence: a key with an empty value (`match_width =`) is dropped at load ("No value found"), so it counts as absent (XM110 reports it). A TextureOverride with both `hash` and a resource key warns "Cannot use hash= and match options together!" and takes the hash path; the finding sits on each such key and says it is ignored. The keys that conflict with `hash` are the 15 resource keys: `match_type`, `match_usage`, `match_bind_flags`, `match_cpu_access_flags`, `match_misc_flags`, `match_byte_width`, `match_stride`, `match_mips`, `match_format`, `match_width`, `match_height`, `match_depth`, `match_array`, `match_msaa` and `match_msaa_quality`. The draw-call keys (`match_first_vertex`, `match_first_index`, `match_first_instance`, `match_vertex_count`, `match_index_count`, `match_instance_count`), `match_priority` and `filter_index` apply alongside `hash` and never warn.
- **XM113:** applies to every key the spec types as `hash`. The DLL reads `%16llx` and the whole value, so `0x` prefixes, short forms and a leading `+` or `-` (`%llx` follows the C standard; `-` wraps to `ffffffff…`) parse (warning), while anything else is rejected and the key counts as missing (error). TextureOverride hashes are cast to 32 bits, so more than 8 digits is an error there; other sections accept 8 or 16 digits (shader hashes are 64-bit). A severity set in `xxmi.toml` replaces the per-finding one.
- **XM114:** the keys are the section's own settings from the spec (`TextureOverride` and `ShaderOverride`): ParseCommandList skips them before it reads flow control and the `GetIni*` readers never look at `if`, so a copy inside a branch is not conditional. `handling` is a command, not a setting, so it isn't flagged. The fix applies when one chain has an `else` and every branch sets the key once to the same value: it adds one copy above the `if` (same indent) and deletes the copies. Only the first copy's diagnostic carries it, and its line break matches the file's.
- **XM115:** a `;` at the start of a value or after a blank is part of the value for the DLL, so the line is read wrong. A `;` glued to the value (`1;c`) is reported where the grammar starts a comment, so not inside quotes, a URL or a name that keeps it (`a;b.hlsl`). A glued `;` is left to XM105, XM113, XM207 and XM208 on the values they report whole, and is not reported where the DLL stops reading before it (`iteration`, `filter_refresh_rate`, `fix_ZRepair_DepthTextureHash`). On `if $a ; c`, `else ; x` or `endif;` the DLL compares or parses the text with the comment (`ParseCommandListFlowControl`), so the line fails and the branch is lost, hence the error; XM106 adds no second `endif` for a commented one. A command without a `=` (`drawauto ; c`) is XM108's alone. The other rules judge the line without its comment, so `preset = Foo ; x` and `draw = 1;2,0` get this finding alone. The fix's line break matches the file's. XM113 skips a value with a blank before the `;`.
- **XM116:** follows `parse_masked_flags_field`, which takes `0`, `0x20`, `0x20 / 0x28` or flags split at single spaces, each with at most one sign. One bad flag makes the DLL drop the whole filter, hence the error. Names come from the table of the key in `enums.json` and match in any case. A `;` after the flags is XM115's. XM001 leaves these lines to this rule, so `write-read` is one finding that asks for a space.
- **XM117:** applies to keys of type `int-list`, which the DLL reads with `%d,%d,…` for up to 10 numbers. A `;`, or a comma or blanks at the end, lose nothing and are not reported. `iteration` stops at the first number below 1, and with no number left the override never applies (error); `filter_refresh_rate` keeps any number. XM001 leaves these lines to this rule.
- **XM202:** covers resource and pool references on both sides of `=`. `ParseTargetCustomResource` fails for an undeclared destination too.
- **XM203:** checks locals first (declared earlier in the same section), then `$\ns\name`, then the global name, as `parse_command_list_var_name` does. The DLL rejects the line, which is why it is an error: an undeclared assignment target fails in `CommandArgumentReader::GetVariable` (`ParseCommandListVariableAssignment`, `CommandList.cpp`), an undeclared operand in `CommandListOperand::parse_variable` (every expression and `if` condition), and `ParseCommandList` (`IniHandler.cpp`) then logs "Unrecognised entry". A reference with an explicit namespace (`$\ns\var`) is a warning instead, because the variable may live in a mod or library the analysis didn't load. Variables the library snapshot declares resolve, so they are not reported. The fix renames to a close declared name (the locals of the section and the globals the file reaches), else adds `global $name` after the last line of the file's first `[Constants]`; with none it opens one after the file's top-level keys (`namespace`, `condition`, in any order) and the blank lines after them, above the first section's comment block. A single file of a multi-file mod is linted without its sibling `.ini` files, so a global declared in a sibling is reported and the fix would declare a duplicate: lint the mod folder, not one file. It is the file's own `[Constants]` because the DLL namespaces a global by the file declaring it (`ParseConstantsSection`). A name with an explicit namespace, or one that is also a local elsewhere in the file, gets no fix. Line breaks match the file's.
- **XM204 / XM205:** only check files being linted, never libraries (`Core/` under a package) or d3dx.ini. For XM204, globals in those files are a library's API for other mods, so they're exempt. The fix deletes the declaration's line (comments above it stay); a global another mod outside the workspace reads would then be undeclared, so it stays an offered action.
- **XM207:** only covers `include =`. A missing file gives the DLL's "Error opening" overlay warning, while a missing `include_recursive` folder is only logged at info level, so it isn't reported.
- **XM208:** tries the ini's folder first, then the 3DMigoto folder, like `ParseResourceSection`, and skips absolute paths.
- **XM209:** `ParseConstantsSection` registers globals from `[Constants]` only, and `RegisterGlobalVariable` refuses a name it already holds, so the first declaration wins (flags included, `persist` too) and the DLL warns "Redeclaration". Names compare case-insensitively and per namespace. The scope is one file; its declarations XM204 leaves to this rule.
- **XM210:** `declare_local_variable` refuses a name that the section's scope stack already holds ("Illegal redeclaration of local variable") and the line is dropped. `if` opens a scope, `elif` and `else` clear it, `endif` closes it, so sibling branches may reuse a name. A local that masks a global is only a notice there, so it isn't reported. Its declarations XM204 leaves to this rule.
- **XM211:** the first declaration wins, `locked` included, across every file of the namespace that sees the declaration (the same files as for XM107), in the DLL's load order (files the DLL doesn't load don't count). When that declaration is `locked`, each later one (`global`, `persist` or `locked`) is reported, in the same file or another: its value never applies. XM209 leaves those declarations to this rule.
- **XM212:** the target of an assignment goes through `GetVariable`, which fails on a `locked` variable whatever the namespace, so the line is dropped. It covers every command-list section including `[Constants]` itself (its non-`global` lines are parsed as a command list), `$ns\x` qualified names, and `store`. A `local` of the same name wins the lookup, so assigning it is fine. `[Key…]` and `[Preset…]` sections aren't command lists, but `Override::ParseIniSection` reads each `$var = …` key through the same `GetVariable`, so a `locked` target fails there too (the value is skipped) and is reported.
- **XM305:** runs only under the `zzmi` profile. A resource copy with no `ref`, `reference`, `copy` or `copy_desc` into a custom resource is a copy (`parse_resource_copy_operation`, `CommandList.cpp`), and `ResourceCopyOperation::run` repeats it each time the line runs, so a slot set in a command list that runs per draw copies per draw. It reports `Resource\ZZMI\<Name>` (SlotFix's namespace, not `ZZMIv1`) on the left of a line in a command-list section whose source is a `Resource…` section, and only when the slot resolves to a declared section (from the library snapshot or a loaded file). `null`, slot sources and the other namespaces are left alone. The quick fix inserts `ref ` before the value, which is the form SlotFix documents; it changes a copy into a binding of the same resource, so a later change to the source shows through.
- **XM306:** runs only under the `zzmi` profile. The DLL doesn't compare the two values: `override_byte_stride` is multiplied by `override_vertex_count` into the size a matching buffer is grown to (`IniHandler.cpp`, `HackerDevice.cpp`), and `vb0` binds whatever stride its resource carries. A mismatch can be intended, so the rule is a ZZMI-Hub convention and reports only what the files settle: the TextureOverride has `override_vertex_count` (otherwise the DLL ignores the stride) and a literal `override_byte_stride`; it binds `vb0` once, outside any `if`, to a Resource that has a `filename` or `data`, one literal `stride` and no copy into it; and no command list or custom shader it runs, however deeply nested, can be unresolved or bind any `vb<n>` (a called list's buffers can't be told apart from the override's own). Library lists from the bundled snapshot (`CommandList\ZZMI\SetTextures`) hold no lines and are assumed not to bind a mod's buffers, so calling them doesn't turn the rule off. The hash can match any vertex buffer, so a TextureOverride that binds another buffer (`vb1` and up, in any branch) is skipped unless the value equals the strides of all its bound buffers added up, which gets its own message, and one with `handling = skip` is skipped too, since its stride is deliberate. The rule is a hint, not the warning ZZMI-Hub asked for, because a difference can be intended and the DLL compares nothing. A TextureOverride that binds no `vb0` (the usual vertex-limit-raise override) is not checked. There is no quick fix.
- **XM307:** runs only under the `gimi` profile, whose dialect is the GIMI DLL (XXMI-Libs-Package v0.1.0), and reports anything the spec stamps `gimi: false`, through the parser's nodes: section headers (once, with nothing for their content; the DLL warns "Unknown section" and never reads the keys, `IniHandler.cpp` L440), keys and commands (the DLL drops the line, L1993), the `locked` modifier (parsed as part of the variable name, so the declaration is rejected), resource members (`->width`), run-time values (`frame_number`, `fps`), value-form commands (`run = SnapshotInitialTextures`) and uses of a defined pool. An unknown function or operator (`abs()`, `&`, `<<`) fails the whole line (`CommandList.cpp` L3460, L3491, L3821). Keys of the sections that only configure the DLL (`Logging`, `System`, `Device`, `Rendering`, `Hunting`) are hints, since the latest GIMI-Package ships a few such settings the v0.1.0 DLL ignores. Names the spec lacks are XM101, XM102 and XM202's, never XM307's. The extractor doesn't model the `resource_copy`, `filter` and `pool` command forms, nor `BuiltIn…` section bodies and `$Pool…[i]` variables, so those are not reported. There is no quick fix.
- **XM403:** `ParseCommandList` lower-cases the whole line before `ParseCommandListFlowControl`, so `If`, `ELSE IF` and `EndIf` work and the rule is style only. Section headers are checked too: the type prefix (`[textureoverrideFoo]`, `[constants]`) is compared with the spelling in the DLL's section tables (`IniHandler.cpp:43-81`), and only the prefix is reported and fixed, because the DLL compares section names case-insensitively (`WStringInsensitiveLess`, `IniHandler.cpp:172`) and so no reference breaks. Keys, commands, values, variables and names you choose are not checked: their casing is your preference. There is no off-by-default switch for `XM4xx` yet: it runs in the CLI, the language server and the MCP server like any other rule, and `XM403 = "off"` in `xxmi.toml` turns it off, and `--rules` runs only the ids it lists.

`pnpm test:corpus` lints every root and diffs per-rule counts against `corpus/.baseline.json` (`lint` key); with `--strict` any lint error fails.

## Configuration

`xxmi.toml` at the workspace or mod root. The nearest one up the tree wins, and settings merge with defaults. `[rules]` and `profile` are read today; `profile` picks the game profile for the package (see `docs/01-language-model.md` §5).

```toml
profile = "zzmi"              # read: the game profile of the package
package = "../.."             # planned; not read yet (packages are auto-detected today)

[rules]
XM204 = "off"
XM401 = "warning"

[rules.XM402]
min_repeats = 4
```

Inline suppression: `; xxmi-disable-next-line XM204` and `; xxmi-disable XM401` … `; xxmi-enable XM401`. These are plain comments to the DLL.

## Testing

`fixtures/rules/XM201/{bad.ini, good.ini, expected.json}`. The test runner asserts exact diagnostic IDs and ranges. Every rule needs at least one `bad` and one `good` fixture. Rules with quick fixes also need `fixed.ini`, and applying the fix to `bad.ini` must equal `fixed.ini`.

`fixtures/arguments/*.ini` are tables of commands and their mistakes: a line is followed by a `;~ <severity> <id>: <message>` comment for each finding on it, and a line without one must be clean.

Corpus regression: `pnpm test:corpus` runs every rule over `corpus/` and diffs counts per rule against `corpus/.baseline.json`. A big jump in any rule means a false-positive regression.

## Rule reference

One heading per implemented rule. The headings are the `docUrl` anchors that `xxmi capabilities --json` returns. Severities are the defaults; `xxmi.toml` can change them.

### XM001

Default severity: error. Parse error (tree-sitter ERROR/MISSING node). Quick fix: no.

### XM002

Default severity: warning. File isn't valid UTF-8 (likely GBK/Shift-JIS). Quick fix: no.

### XM003

Default severity: warning. Preamble line other than `namespace` / `condition` (the DLL ignores it). Quick fix: yes (comments the line out).

### XM005

Default severity: warning. Text after the `]` of a section header (the DLL ignores it). A `;` comment there is not reported. Quick fix: yes (removes the text).

### XM006

Default severity: warning. Section header with no closing `]` (the DLL takes the rest of the line as the name). Quick fix: yes (adds the `]`).

### XM101

Default severity: error. Unknown section prefix (not in the command-list or regular section tables), or a part of a `[ShaderRegex…]` that the DLL doesn't have. Quick fix: yes for a prefix, when exactly one known prefix is that close (swaps the misspelt leading characters and keeps the rest of the name; not when a section already has the new name).

### XM102

Default severity: warning. Unknown key for this section kind. Quick fix: yes.

### XM103

Default severity: error. Bare line (no `=`) in a section that doesn't allow it. Quick fix: yes (comments the line out).

### XM104

Default severity: warning. Duplicate key not in the DLL's duplicate whitelist. Quick fix: yes (deletes the later line).

### XM105

Default severity: error. Invalid enum value (resource `type`, `format`, key `type`, …). Quick fix: yes.

### XM106

Default severity: error. Unbalanced `if`/`elif`/`else`/`endif`. Quick fix: yes (adds the missing `endif`; other imbalances have none).

### XM107

Default severity: warning, graded per finding when the first copy is in another file: error for a mesh resource or mesh command list, info for an identical copy. Duplicate section name within the same namespace, among files that see each other. Quick fix: no.

### XM108

Default severity: error, lowered to warning per finding for what the DLL accepts but ignores. Missing, skipped, extra, swapped or wrong argument of a command, an expression function, a `->member` or a flow keyword, and a function, member or slot that the DLL doesn't have. Quick fix: yes, for a misspelt option, function or member with one close match, and for a `run` value that XXMI renamed.

### XM109

Default severity: error. Unknown operator or malformed expression. Quick fix: no.

### XM110

Default severity: warning, raised to error per finding where 3DMigoto and XXMI before 0.2.0 crash on the empty value (`$x =`, `x =`, `draw =`). Key with no value (newer versions ignore the line). Quick fix: yes (comments the line out).

### XM111

Default severity: error. `if` / `elif` / `else` / `endif` outside a command list, or in the preamble. Quick fix: no.

### XM112

Default severity: warning. TextureOverride with no `hash` and no resource-description `match_*` key, or with both (one finding per `match_*` key, which the DLL ignores); ShaderOverride with no `hash`. Quick fix: no.

### XM113

Default severity: error, lowered to warning per finding for forms the DLL accepts but that aren't canonical. Hash value the DLL can't read as hex. Quick fix: no.

### XM114

Default severity: info. TextureOverride / ShaderOverride setting written inside an `if`; the DLL reads it unconditionally. Quick fix: yes, when every branch of a chain with an `else` sets it to the same value (moves it above the `if`).

### XM115

Default severity: warning, raised to error per finding on `if`, `elif`, `else` and `endif` lines, which the DLL rejects. `;` comment after a value or a flow keyword (the DLL keeps it in the line). Quick fix: yes (moves the comment above the line).

### XM116

Default severity: error. `match_bind_flags`, `match_cpu_access_flags` or `match_misc_flags` value the DLL rejects, which drops the filter: a flag of another key, an unknown or repeated flag, flags with no space between them, or a tab or double space. Quick fix: yes, for a misspelt name with one close match and for the separators.

### XM117

Default severity: warning, raised to error per finding when the DLL reads no number from `iteration`, so the override never applies. `iteration` or `filter_refresh_rate` list the DLL reads only in part. Quick fix: no.

### XM201

Default severity: error. Unresolved `run = CommandList…` / `CustomShader…` or `preset = …` / `exclude_preset = …` target. Quick fix: yes. Not reported when no MI was detected (the `xxmi` fallback) and a bundled library defines the name without a namespace.

### XM202

Default severity: error. Unresolved resource reference (`ref`, `copy`, `Resource\N\X`, pools). Quick fix: yes.

### XM203

Default severity: error, but a warning for a variable with an explicit namespace (`$\ns\var`), whose declaring file may simply not be loaded. Variable used but never declared; the DLL drops the line. Quick fix: yes (renames to a close declared name, else declares it with `global` in `[Constants]`).

### XM204

Default severity: warning. Variable declared but never used. Quick fix: yes (deletes the declaration line).

### XM205

Default severity: info. Section defined but never referenced (CommandList, Resource, CustomShader). Quick fix: no.

### XM206

Default severity: error, but a warning for a variable (`$\N\var`), whose declaring file may simply not be loaded. Unresolved namespace in `\N\name`. Quick fix: no.

### XM207

Default severity: error. Include target file not found (`include =`). Quick fix: no.

### XM208

Default severity: warning. `filename =` points to a missing file. Quick fix: no.

### XM209

Default severity: warning. Global declared twice in `[Constants]`; the DLL keeps the first. Quick fix: no.

### XM210

Default severity: error. Local redeclared where an earlier local of the same name is visible; the DLL drops the line. Quick fix: no.

### XM211

Default severity: error. `global locked` declared again; the DLL keeps the first declaration, so the new value never applies. Quick fix: no.

### XM212

Default severity: error. Assignment to a `locked` global; the DLL rejects the line. Quick fix: no.

### XM305

Default severity: warning. A `Resource\ZZMI\<Name>` slot assigned from a resource with no `ref`: the DLL copies it each time the line runs. Only reported under the `zzmi` profile. Quick fix: yes (inserts `ref `).

### XM306

Default severity: hint (a difference can be intended; the DLL never compares the two). `override_byte_stride` differs from the `stride` of the resource the same TextureOverride binds to `vb0`. Only reported under the `zzmi` profile. Quick fix: no.

### XM307

Default severity: warning (hint for keys in `Logging`, `System`, `Device`, `Rendering` and `Hunting`). Syntax the GIMI DLL (v0.1.0) lacks; only reported under the `gimi` profile. Quick fix: no.

### XM403

Default severity: hint. Flow keyword (`if`, `elif`, `else`, `endif`) that isn't lowercase, or a section header whose type (`TextureOverride`, `Resource`, `Constants`, …) isn't spelled as in the DLL; the DLL accepts any case. Keys, commands, values, variables and names you choose are not checked. Quick fix: yes (lowercases the keyword, or respells the section type and leaves the rest of the name).
