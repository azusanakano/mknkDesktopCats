#ifndef MKNK_VERSION_UI_H
#define MKNK_VERSION_UI_H
#include "app_version.h"

#define ID_VERSION_INFO 1200u

static void show_app_message(HWND owner, const WCHAR* text, const WCHAR* title) {
  const MSGBOXPARAMSW params = {
    .cbSize = sizeof(MSGBOXPARAMSW), .hwndOwner = owner, .hInstance = g_instance,
    .lpszText = text, .lpszCaption = title, .dwStyle = MB_USERICON, .lpszIcon = APP_ICON_RESOURCE
  };
  CALL(MessageBoxIndirectW)(&params);
}

static int handle_version_info(UINT id) {
  if (id != ID_VERSION_INFO) return 0;
  show_app_message(g_controller, (const WCHAR*)APP_ABOUT_TEXT_W, W("バージョン情報"));
  return 1;
}

#endif
