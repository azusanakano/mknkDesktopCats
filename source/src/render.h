#ifndef MKNK_RENDER_H
#define MKNK_RENDER_H

/* Resize only at a size change. Cache every complete body sprite in
   both directions; no blending, limb deformation or image decoding per tick. */
static void scale_sprite(BYTE* dest, const BYTE* source, int size, int direction) {
  for (int y = 0; y < size; y++) {
    int sy = y * SOURCE_H / size;
    for (int x = 0; x < size; x++) {
      int sx = x * SOURCE_W / size;
      if (direction < 0) sx = SOURCE_W - 1 - sx;
      mem_copy(dest + ((SIZE_T)y * size + x) * 4u,
               source + ((SIZE_T)sy * SOURCE_W + sx) * 4u, 4u);
    }
  }
}

static void create_frame_cache(Pet* pet, int size) {
  SIZE_T frameBytes = (SIZE_T)size * size * 4u;
  int count = CACHED_FRAMES_PER_CAT;
  if (pet->frameCache) CALL(HeapFree)(g_heap, 0, pet->frameCache);
  pet->frameCache = (BYTE*)CALL(HeapAlloc)(g_heap, 0, frameBytes * count * 2u);
  if (!pet->frameCache) return; /* Fall back to scaling the changed frame only. */
  for (int direction = 0; direction < 2; direction++) {
    for (int frame = 0; frame < count; frame++) {
      scale_sprite(pet->frameCache + (direction * count + frame) * frameBytes,
                   frame_pixels(pet->id, frame), size, direction ? -1 : 1);
    }
  }
}

static void destroy_surface(PetSurface* surface) {
  if (surface->oldBitmap) CALL(SelectObject)(surface->memdc, surface->oldBitmap);
  if (surface->memdc) CALL(DeleteDC)(surface->memdc);
  if (surface->bitmap) CALL(DeleteObject)(surface->bitmap);
  mem_zero(surface, sizeof(*surface));
}

/* Use a separate DC so a failed selection leaves the live bitmap selected. */
static int prepare_surface(PetSurface* surface, int size) {
  BITMAPINFO info;
  void* pixels = NULLPTR;
  HDC screen = CALL(GetDC)(NULLPTR);
  if (!screen) return 0;
  surface->memdc = CALL(CreateCompatibleDC)(screen);
  if (surface->memdc) {
    mem_zero(&info, sizeof(info));
    info.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    info.bmiHeader.biWidth = size;
    info.bmiHeader.biHeight = -size;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    surface->bitmap = CALL(CreateDIBSection)(screen, &info, DIB_RGB_COLORS, &pixels, NULLPTR, 0);
  }
  CALL(ReleaseDC)(NULLPTR, screen);
  if (surface->bitmap && pixels)
    surface->oldBitmap = CALL(SelectObject)(surface->memdc, surface->bitmap);
  if (!surface->oldBitmap) {
    destroy_surface(surface);
    return 0;
  }
  surface->pixels = (BYTE*)pixels;
  surface->size = size;
  return 1;
}

/* Ownership moves to the pet. The optional cache can be rebuilt in place. */
static void install_surface(Pet* pet, PetSurface* prepared) {
  destroy_surface(&pet->surface);
  pet->surface = *prepared;
  mem_zero(prepared, sizeof(*prepared));
  pet->rendered = 0;
  create_frame_cache(pet, pet->surface.size);
}

static int create_pet_surface(Pet* pet, int size) {
  PetSurface prepared = {0};
  if (!prepare_surface(&prepared, size)) return 0;
  install_surface(pet, &prepared);
  return 1;
}

static void destroy_pet_surface(Pet* pet) {
  if (pet->frameCache) CALL(HeapFree)(g_heap, 0, pet->frameCache);
  pet->frameCache = NULLPTR;
  destroy_surface(&pet->surface);
  pet->rendered = 0;
}

static void blend_pixel(BYTE* pixel, BYTE red, BYTE green, BYTE blue, BYTE alpha) {
  unsigned int inverse = 255u - alpha;
  unsigned int sourceB = (unsigned int)blue * alpha / 255u;
  unsigned int sourceG = (unsigned int)green * alpha / 255u;
  unsigned int sourceR = (unsigned int)red * alpha / 255u;
  pixel[0] = (BYTE)(sourceB + (unsigned int)pixel[0] * inverse / 255u);
  pixel[1] = (BYTE)(sourceG + (unsigned int)pixel[1] * inverse / 255u);
  pixel[2] = (BYTE)(sourceR + (unsigned int)pixel[2] * inverse / 255u);
  pixel[3] = (BYTE)(alpha + (unsigned int)pixel[3] * inverse / 255u);
}

static void draw_heart(Pet* pet, int centerX, int topY, int scale, BYTE red, BYTE green, BYTE blue) {
  static const char shape[][18] = {
    "..####.....####..",
    ".######...######.",
    "########.########",
    "#################",
    "#################",
    ".###############.",
    "..#############..",
    "...###########...",
    "....#########....",
    ".....#######.....",
    "......#####......",
    ".......###.......",
    "........#........"
  };
  int width = (int)sizeof(shape[0]) - 1;
  int height = (int)(sizeof(shape) / sizeof(shape[0]));
  int size = pet->surface.size;
  int left = centerX - width * scale / 2;
  for (int y = 0; y < height * scale; y++) {
    int py = topY + y;
    if (py < 0 || py >= size) continue;
    const char* row = shape[y / scale];
    for (int x = 0; x < width * scale; x++) {
      int px = left + x;
      if (px < 0 || px >= size || row[x / scale] != '#') continue;
      blend_pixel(pet->surface.pixels + ((SIZE_T)py * size + px) * 4u, red, green, blue, 232);
    }
  }
}

static void render_pet(Pet* pet) {
  int size, frame, pose, hearts, sameContent;
  POINT destination;
  POINT sourcePoint = {0, 0};
  SIZE windowSize;
  BLENDFUNCTION blend = {AC_SRC_OVER, 0, 255, AC_SRC_ALPHA};
  if (!pet->hwnd || !pet->visible || g_fullscreenHidden) return;
  size = g_sizes[g_settings.sizeIndex];
  if (!pet->surface.pixels || pet->surface.size != size) {
    if (!create_pet_surface(pet, size)) return;
  }
  frame = int_clamp(pet->frame, 0, FRAME_COUNT - 1);
  if (uses_run_gait(pet->behavior.state, g_settings.speedIndex)) {
    frame = FRAME_COUNT + run_pose(&pet->reference);
  }
  destination.x = pet->x;
  destination.y = pet->y;
  pose = gesture_pose(pet->behavior.state, pet->behavior.elapsedTicks);
  hearts = pet->loveTicks > 0 ? 1 : 0;
  sameContent = pet->rendered && pet->renderedFrame == frame &&
                pet->renderedGesture == pose &&
                pet->renderedDirection == pet->direction && pet->renderedHearts == hearts;
  if (sameContent) {
    if (pet->renderedX == destination.x && pet->renderedY == destination.y) return;
    /* Microsoft documents NULL source, size, blend and zero flags for a
       position-only update; reuse the compositor's existing pixels. */
    if (CALL(UpdateLayeredWindow)(pet->hwnd, NULLPTR, &destination, NULLPTR,
                                 NULLPTR, NULLPTR, 0, NULLPTR, 0)) {
      pet->renderedX = destination.x;
      pet->renderedY = destination.y;
    } else pet->rendered = 0;
    return;
  }
  if (pose) {
    gesture_render(pet->surface.pixels, frame_pixels(pet->id, frame), size,
                   pet->direction, pet->id, pose);
  } else if (pet->frameCache) {
    SIZE_T frameBytes = (SIZE_T)size * size * 4u;
    int index = frame + (pet->direction < 0 ? CACHED_FRAMES_PER_CAT : 0);
    mem_copy(pet->surface.pixels, pet->frameCache + index * frameBytes, frameBytes);
  } else {
    scale_sprite(pet->surface.pixels, frame_pixels(pet->id, frame), size, pet->direction);
  }
  if (hearts) {
    int scale = size >= 270 ? 2 : 1;
    draw_heart(pet, size / 2, 8, scale, 255, 92, 156);
  }
  windowSize.cx = windowSize.cy = size;
  pet->rendered = CALL(UpdateLayeredWindow)(pet->hwnd, NULLPTR, &destination, &windowSize,
                                           pet->surface.memdc, &sourcePoint, 0, &blend, ULW_ALPHA) != 0;
  if (pet->rendered) {
    pet->renderedFrame = frame;
    pet->renderedGesture = pose;
    pet->renderedDirection = pet->direction;
    pet->renderedHearts = hearts;
    pet->renderedX = destination.x;
    pet->renderedY = destination.y;
  }
}

#endif
