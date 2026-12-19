/* Run the production save path against an in-memory INI and a staging file. */
#include <assert.h>
#include <stdio.h>
#include <string.h>
#include "../src/main.c"

static int current[11], staged[11], pending, saves, attempted, failAt, failRename;
static int exists = 1, readOnly, noTemp, failCopy, directoryCalls;
static const WCHAR* appData = L"C:\\Test";
static DWORD lastError;
static const WCHAR* const keys[] = {
  L"yuri-visible", L"onyankopon-visible", L"paused", L"click-through", L"auto-hide-fullscreen",
  L"size", L"speed", L"yuri-x", L"yuri-y", L"onyankopon-x", L"onyankopon-y"
};

static int same(const WCHAR* a, const WCHAR* b) {
  return a && b && wide_len(a) == wide_len(b) && !memcmp(a, b, wide_len(b) * 2);
}

static DWORD MSABI environment(const WCHAR* name, WCHAR* path, DWORD size) {
  assert(same(name, L"APPDATA"));
  if (!appData) return 0;
  if (wide_len(appData) >= size) return wide_len(appData) + 1;
  wide_copy(path, appData, size);
  return wide_len(path);
}
static BOOL MSABI mkdir_stub(const WCHAR* path, void* security) {
  assert(same(path, g_settingsDirectory) && !security);
  directoryCalls++;
  return TRUE;
}
static DWORD MSABI attributes(const WCHAR* path) {
  assert(same(path, L"C:\\Test\\mknkDesktopCats\\settings.ini"));
  lastError = exists ? 0 : 2;
  return exists ? (readOnly ? 1u : 0x80u) : 0xffffffffu;
}
static DWORD MSABI get_error(void) { return lastError; }
static UINT MSABI staging_file(const WCHAR* directory, const WCHAR* prefix, UINT unique, WCHAR* path) {
  assert(!pending && !unique && prefix && same(directory, L"C:\\Test\\mknkDesktopCats"));
  if (noTemp) return 0;
  wide_copy(path, L"C:\\Test\\mknkDesktopCats\\cat.tmp", 260);
  memset(staged, 0, sizeof(staged));
  pending = 1;
  return 1;
}
static BOOL MSABI copy_file(const WCHAR* src, const WCHAR* dst, BOOL exclusive) {
  assert(pending && same(src, g_settingsPath) && !exclusive);
  assert(same(dst, L"C:\\Test\\mknkDesktopCats\\cat.tmp"));
  if (failCopy) return FALSE;
  memcpy(staged, current, sizeof(staged));
  return TRUE;
}
static BOOL MSABI write_profile(const WCHAR* section, const WCHAR* key, const WCHAR* value,
                                const WCHAR* file) {
  assert(same(section, L"desktop-cats"));
  int* data = same(file, g_settingsPath) ? current : staged;
  if (data == staged) assert(pending && same(file, L"C:\\Test\\mknkDesktopCats\\cat.tmp"));
  if (++attempted == failAt) return FALSE;
  for (int i = 0; i < 11; i++) if (same(key, keys[i])) {
    int negative = *value == '-';
    int n = 0;
    for (value += negative; *value; value++) {
      assert(*value >= '0' && *value <= '9');
      n = n * 10 + *value - '0';
    }
    data[i] = negative ? -n : n;
    return TRUE;
  }
  assert(0);
  return FALSE;
}
static BOOL MSABI replace_file(const WCHAR* from, const WCHAR* to, DWORD flags) {
  assert(pending && same(from, L"C:\\Test\\mknkDesktopCats\\cat.tmp"));
  assert(same(to, g_settingsPath) && (flags & 1));
  if (failRename) return FALSE;
  memcpy(current, staged, sizeof(current));
  saves++;
  pending = 0;
  return TRUE;
}
static BOOL MSABI delete_file(const WCHAR* path) {
  assert(pending && same(path, L"C:\\Test\\mknkDesktopCats\\cat.tmp"));
  pending = 0;
  return TRUE;
}

void* __imp_GetEnvironmentVariableW = environment;
void* __imp_CreateDirectoryW = mkdir_stub;
void* __imp_GetFileAttributesW = attributes;
void* __imp_GetLastError = get_error;
void* __imp_GetTempFileNameW = staging_file;
void* __imp_CopyFileW = copy_file;
void* __imp_WritePrivateProfileStringW = write_profile;
void* __imp_MoveFileExW = replace_file;
void* __imp_DeleteFileW = delete_file;

int main(void) {
  init_settings_path();
  g_settings = (Settings){.paused = 1, .clickThrough = 1, .sizeIndex = 2, .speedIndex = 1};
  g_pets[0] = (Pet){.visible = 1, .motion = {.x = -120, .baseY = 57, .y = 9}};
  g_pets[1] = (Pet){.motion = {.x = 330, .baseY = -45}};
  const int expected[] = {1, 0, 1, 1, 0, 2, 1, -120, 57, 330, -45};
  save_settings();
  assert(!attempted && !pending);
  g_positionsReady = 1;
  exists = 0;
  save_settings();
  assert(!memcmp(current, expected, sizeof(expected)) && !pending);
  exists = 1;
  g_pets[0].visible = 0;
  g_pets[1].motion.baseY = 85;
  for (failAt = 1; failAt <= 11; failAt++) {
    attempted = 0;
    save_settings();
    assert(!memcmp(current, expected, sizeof(expected)) && !pending);
  }
  failAt = 0;
  int* failures[] = {&readOnly, &noTemp, &failCopy, &failRename};
  for (int i = 0; i < 4; i++) {
    *failures[i] = 1;
    save_settings();
    assert(!memcmp(current, expected, sizeof(expected)) && !pending);
    *failures[i] = 0;
  }
  save_settings();
  assert(!pending && saves == 2 && current[0] == 0 && current[10] == 85);
  WCHAR tooLong[521];
  for (int i = 0; i < 520; i++) tooLong[i] = 'a';
  tooLong[520] = 0;
  const WCHAR* invalid[] = {NULL, L"", tooLong, L"relative", L"C:relative", L"\\root", L"/root"};
  for (size_t i = 0; i < sizeof(invalid) / sizeof(invalid[0]); i++) {
    appData = invalid[i];
    init_settings_path();
    attempted = 0;
    save_settings();
    assert(!attempted && !pending && !g_settingsPath[0] && directoryCalls == 1);
  }
  appData = L"\\\\server\\share\\profile";
  init_settings_path();
  assert(same(g_settingsPath, L"\\\\server\\share\\profile\\mknkDesktopCats\\settings.ini"));
  appData = L"d:/profiles";
  init_settings_path();
  assert(same(g_settingsPath, L"d:/profiles\\mknkDesktopCats\\settings.ini") && directoryCalls == 3);
  puts("settings: absolute profile paths, interrupted writes, copy and replace failures, cleanup and retry PASS");
  return 0;
}
