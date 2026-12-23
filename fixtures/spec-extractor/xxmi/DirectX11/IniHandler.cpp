// Synthetic XXMI-shaped IniHandler.cpp for spec-extractor tests.
struct Section {
	wchar_t *section;
	bool prefix;
};
static Section CommandListSections[] = {
	{L"TextureOverride", true},
	{L"CommandList", true},
	{L"Constants", false},
};
static Section RegularSections[] = {
	{L"Pool", true},     // XXMI only
	{L"Resource", true},
	{L"Key", true},
	{L"Include", true},
	{L"Logging", false},
	{L"Loader", false},
	{L"Rendering", false},
};
static Section AllowLinesWithoutEquals[] = {
	{L"Profile", false},
};

static bool whitelisted_duplicate_key(const wchar_t *section, const wchar_t *key)
{
	if (!_wcsnicmp(section, L"key", 3)) {
		if (!_wcsicmp(key, L"key") || !_wcsicmp(key, L"back"))
			return true;
	}
	if (!_wcsicmp(section, L"include"))
		return true;
	return false;
}

static bool DoesSectionAllowLinesWithoutEquals(const wchar_t *section)
{
	return SectionInList(section, AllowLinesWithoutEquals, ARRAYSIZE(AllowLinesWithoutEquals))
		|| IsCommandListSection(section);
}

static void ParseIniSectionLine(wstring *wline, wstring *section, int *warn_duplicates)
{
	if (IsCommandListSection(section->c_str())) {
		if (*warn_duplicates == 1)
			*warn_duplicates = 0;
	}
}

static void ParseIncludedIniFiles()
{
	/* A comment with L"not_a_key" must be ignored. */
	switch (key->size()) {
	case 7:
		if (!wcscmp(key->c_str(), L"include"))
			continue;
		break;
	case 17:
		if (!wcscmp(key->c_str(), L"include_recursive"))
			continue;
		break;
	}
	GetIniString(L"Include", L"user_config", L"d3dx_user.ini", &tmp);
}

static CustomResource* ParseResourceSection(const wchar_t* section_name, const wchar_t* suffix)
{
	custom_resource->max_copies_per_frame = GetIniInt(section_name, L"max_copies_per_frame", 0, NULL);
	if (GetIniStringAndLog(section_name, L"filename", 0, setting, MAX_PATH)) {
		// L"commented_out" is not a key
	}
	custom_resource->override_type = GetIniEnumClass(section_name, L"type", CustomResourceType::INVALID, NULL, CustomResourceTypeNames);
	if (GetIniString(section_name, L"format", 0, setting, MAX_PATH)) {
		custom_resource->override_format = ParseFormatString(setting, true);
	}
	custom_resource->override_color_space = GetIniEnumClass(section_name, L"color_space", CustomColorSpace::DEFAULT, NULL, CustomColorSpaceNames);
	custom_resource->override_width = GetIniInt(section_name, L"width", -1, NULL);
	if (GetIniStringAndLog(section_name, L"bind_flags", 0, setting, MAX_PATH)) {
		custom_resource->override_bind_flags = parse_enum_option_string<const wchar_t*, CustomResourceBindFlags, wchar_t*>
			(CustomResourceBindFlagNames, setting, NULL);
	}
}

static void ParseResourceInitialData(CustomResource *custom_resource, const wchar_t *section)
{
	if (!GetIniStringAndLog(section, L"data", 0, setting, MAX_PATH))
		return;
	// Only the first token may be a format, so the key itself is not one.
	format = ParseFormatString(token.c_str(), false);
}

static CustomResourcePool* ParseResourcePoolSection(const wchar_t* section_name)
{
	int pool_size = GetIniInt(section_name, L"pool_size", 1, NULL);
	pool->index_type = GetIniEnumClass(section_name, L"pool_index_type", PoolIndexType::RING, NULL, PoolIndexTypeNames);
	pool->resource_template = ParseResourceSection(section_name, L"template");
}

#define TEXTURE_OVERRIDE_FUZZY_MATCHES \
	L"match_type", \
	L"match_cpu_access_flags", \
	L"match_format", \
	L"match_depth"

wchar_t *TextureOverrideIniKeys[] = {
	L"hash",
	L"match_priority",
	L"override_byte_stride",
	L"iteration",
	TEXTURE_OVERRIDE_FUZZY_MATCHES,
	NULL
};

wchar_t *TextureOverrideFuzzyMatchesIniKeys[] = {
	TEXTURE_OVERRIDE_FUZZY_MATCHES,
	NULL
};

static void ParseTextureOverrideSections()
{
	hash = (uint32_t)GetIniHash(id, L"Hash", 0, &found);
}

static void parse_texture_override_common(const wchar_t *id, TextureOverride *override, bool register_command_lists)
{
	override->priority = GetIniInt(id, L"match_priority", 0, &found);
	override->override_byte_stride = GetIniInt(id, L"override_byte_stride", -1, NULL);
	if (GetIniString(id, L"Iteration", 0, setting, MAX_PATH)) {
		int id[3] = { 0, 0, 0 };
		swscanf_s(setting, L"%d,%d,%d", id + 0, id + 1, id + 2);
	}
	// Not whitelisted, so parsed as a command, not a key:
	GetIniInt(id, L"not_whitelisted", 0, NULL);
}

static void parse_texture_override_fuzzy_match(const wchar_t *section)
{
	fuzzy->Type = GetIniEnum(section, L"match_type", D3D11_RESOURCE_DIMENSION_UNKNOWN, &found, L"D3D11_RESOURCE_DIMENSION_", ResourceDimensions, ARRAYSIZE(ResourceDimensions), 1);
	if (GetIniStringAndLog(section, L"match_cpu_access_flags", 0, setting, MAX_PATH)) {
		if (parse_masked_flags_field(setting, &fuzzy->CPUAccessFlags.val, &fuzzy->CPUAccessFlags.mask, ResourceCPUAccessFlagNames))
			fuzzy->CPUAccessFlags.op = FuzzyMatchOp::EQUAL;
	}
	if (GetIniStringAndLog(section, L"match_format", 0, setting, MAX_PATH)) {
		fuzzy->Format.val = ParseFormatString(setting, true);
	}
	if (GetIniStringAndLog(section, L"match_depth", 0, setting, MAX_PATH))
		parse_fuzzy_numeric_match_expression(setting, &fuzzy->Depth);
}

static void RegisterPresetKeyBindings()
{
	keys = GetIniStringMultipleKeys(id, L"Key");
	back = GetIniStringMultipleKeys(id, L"Back");
	type = GetIniEnumClass(id, L"type", KeyOverrideType::ACTIVATE, NULL, KeyOverrideTypeNames);
	for (wstring key : back)
		RegisterKeyBinding(L"Back", key.c_str(), cycle_back, 0, delay, release_delay);
	for (wstring key : keys)
		RegisterKeyBinding(L"Key", key.c_str(), preset, 0, delay, release_delay);
}

static void ParseCommandList(const wchar_t *id, CommandList *pre_command_list, CommandList *post_command_list)
{
	if (post_command_list) {
		if (!key->compare(0, 5, L"post ")) {
			key_ptr += 5;
		} else if (!key->compare(0, 4, L"pre ")) {
			key_ptr += 4;
		}
	}
}

void LoadConfigFile()
{
	if (GetPrivateProfileString(L"Logging", L"log_level", L"", log_level, MAX_PATH, iniFile))
		gLogVerbosity = lookup_enum_val(LogVerbosityNames, static_cast<const wchar_t*>(log_level), LogVerbosity::INVALID);
	gLogDebug = GetIniBool(L"Logging", L"debug", false, NULL);
	if (GetIniStringAndLog(L"Rendering", L"fix_ZRepair_DepthTextureHash", 0, setting, MAX_PATH))
		swscanf_s(setting, L"%08lx", &hash);
}

static void InsertBuiltInIniSections()
{
	static const wchar_t text[] =
		L"[BuiltInCommandListUnbindAllRenderTargets]\n"
		L"o0 = null\n"
	;
	ParseIniExcerpt(text);
}
