#include "CommandList.h"

bool ParseCommandListGeneralCommands(const wchar_t *section, const wchar_t *key, wstring *val)
{
	return !wcscmp(key, L"store") && ParseStoreCommand(section, key, val);
}
