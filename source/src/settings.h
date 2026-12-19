#ifndef MKNK_SETTINGS_H
#define MKNK_SETTINGS_H

typedef struct Settings {
  int yuriVisible;
  int onyankoponVisible;
  int paused;
  int clickThrough;
  int autoHideFullscreen;
  int sizeIndex;
  int speedIndex;
  int yuriX;
  int yuriY;
  int onyankoponX;
  int onyankoponY;
} Settings;

static Settings g_settings;
static WCHAR g_settingsDirectory[560];
static WCHAR g_settingsPath[640];

static int path_separator(WCHAR c) {
  return c == '\\' || c == '/';
}

static int absolute_profile_path(const WCHAR* path) {
  if (path_separator(path[0])) return path_separator(path[1]) && path[2] && !path_separator(path[2]);
  int drive = (path[0] >= 'A' && path[0] <= 'Z') || (path[0] >= 'a' && path[0] <= 'z');
  return drive && path[1] == ':' && path_separator(path[2]);
}

static void init_settings_path(void) {
  g_settingsPath[0] = 0;
  DWORD count = CALL(GetEnvironmentVariableW)(W("APPDATA"), g_settingsDirectory, 520u);
  /* A relative profile path can be resolved outside the intended directory. */
  if (!count || count >= 520u || !absolute_profile_path(g_settingsDirectory)) return;
  wide_append(g_settingsDirectory, W("\\mknkDesktopCats"), 560u);
  CALL(CreateDirectoryW)(g_settingsDirectory, NULLPTR);
  wide_copy(g_settingsPath, g_settingsDirectory, 640u);
  wide_append(g_settingsPath, W("\\settings.ini"), 640u);
}

static int read_setting(const WCHAR* key, int fallback) {
  if (!g_settingsPath[0]) return fallback;
  return (int)CALL(GetPrivateProfileIntW)(W("desktop-cats"), key, fallback, g_settingsPath);
}

static void load_settings(void) {
  g_settings.yuriVisible = read_setting(W("yuri-visible"), 1) != 0;
  g_settings.onyankoponVisible = read_setting(W("onyankopon-visible"), 1) != 0;
  g_settings.paused = read_setting(W("paused"), 0) != 0;
  g_settings.clickThrough = read_setting(W("click-through"), 0) != 0;
  g_settings.autoHideFullscreen = read_setting(W("auto-hide-fullscreen"), 1) != 0;
  g_settings.sizeIndex = int_clamp(read_setting(W("size"), 1), 0, 2);
  g_settings.speedIndex = int_clamp(read_setting(W("speed"), 1), 0, 2);
  g_settings.yuriX = read_setting(W("yuri-x"), -30000);
  g_settings.yuriY = read_setting(W("yuri-y"), -30000);
  g_settings.onyankoponX = read_setting(W("onyankopon-x"), -30000);
  g_settings.onyankoponY = read_setting(W("onyankopon-y"), -30000);
}

static int write_setting(const WCHAR* path, const WCHAR* key, int value) {
  WCHAR number[32];
  int_to_wide(value, number, 32u);
  return CALL(WritePrivateProfileStringW)(W("desktop-cats"), key, number, path);
}

static int write_settings(const WCHAR* path, const Settings* s) {
  return write_setting(path, W("yuri-visible"), s->yuriVisible) &&
         write_setting(path, W("onyankopon-visible"), s->onyankoponVisible) &&
         write_setting(path, W("paused"), s->paused) &&
         write_setting(path, W("click-through"), s->clickThrough) &&
         write_setting(path, W("auto-hide-fullscreen"), s->autoHideFullscreen) &&
         write_setting(path, W("size"), s->sizeIndex) &&
         write_setting(path, W("speed"), s->speedIndex) &&
         write_setting(path, W("yuri-x"), s->yuriX) &&
         write_setting(path, W("yuri-y"), s->yuriY) &&
         write_setting(path, W("onyankopon-x"), s->onyankoponX) &&
         write_setting(path, W("onyankopon-y"), s->onyankoponY);
}

/* Stage a complete profile beside the original. Keep any additional sections,
   keys and the original file encoding. Only remove our own temporary file. */
static int store_settings(const Settings* settings) {
  WCHAR temporary[640];
  if (!g_settingsPath[0]) return 0;
  DWORD attributes = CALL(GetFileAttributesW)(g_settingsPath);
  int exists = attributes != INVALID_FILE_ATTRIBUTES;
  if (!exists && CALL(GetLastError)() != ERROR_FILE_NOT_FOUND) return 0;
  if (exists && (attributes & (FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_DIRECTORY |
                              FILE_ATTRIBUTE_REPARSE_POINT))) return 0;
  if (!CALL(GetTempFileNameW)(g_settingsDirectory, W("mkn"), 0, temporary)) return 0;
  if ((!exists || CALL(CopyFileW)(g_settingsPath, temporary, FALSE)) &&
      write_settings(temporary, settings) &&
      CALL(MoveFileExW)(temporary, g_settingsPath, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH))
    return 1;
  CALL(DeleteFileW)(temporary);
  return 0;
}

#endif
