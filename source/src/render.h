#ifndef MKNK_RENDER_H
#define MKNK_RENDER_H

/* Resize only at a size change. Cache every complete body sprite in
   both directions; no blending, limb deformation or image decoding per tick. */
static void create_frame_cache(Pet* pet, int size) {
  SIZE_T frameBytes = (SIZE_T)size * size * 4u;
  int count = CACHED_FRAMES_PER_CAT;
  if (pet->frameCache) CALL(HeapFree)(g_heap, 0, pet->frameCache);
  pet->frameCache = (BYTE*)CALL(HeapAlloc)(g_heap, 0, frameBytes * count * 2u);
  if (!pet->frameCache) return; /* Fall back to scaling the changed frame only. */
  for (int direction = 0; direction < 2; direction++) {
    for (int frame = 0; frame < count; frame++) {
      gesture_render(pet->frameCache + (direction * count + frame) * frameBytes,
                   frame_pixels(pet->id, frame), size, direction ? -1 : 1, pet->id, 0);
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
  frame = int_clamp(pet->motion.frame, 0, FRAME_COUNT - 1);
  if (uses_run_gait(pet->motion.behavior.state, g_settings.speedIndex)) {
    frame = FRAME_COUNT + run_pose(&pet->motion.reference);
  }
  destination.x = pet->motion.x;
  destination.y = pet->motion.y;
  pose = gesture_pose(pet->motion.behavior.state, pet->motion.behavior.elapsedTicks);
  hearts = pet->motion.loveTicks > 0 ? 1 : 0;
  sameContent = pet->rendered && pet->renderedFrame == frame &&
                pet->renderedGesture == pose &&
                pet->renderedDirection == pet->motion.direction && pet->renderedHearts == hearts;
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
  if (!pose && pet->frameCache) {
    SIZE_T frameBytes = (SIZE_T)size * size * 4u;
    int index = frame + (pet->motion.direction < 0 ? CACHED_FRAMES_PER_CAT : 0);
    mem_copy(pet->surface.pixels, pet->frameCache + index * frameBytes, frameBytes);
  } else {
    gesture_render(pet->surface.pixels, frame_pixels(pet->id, frame), size,
                   pet->motion.direction, pet->id, pose);
  }
  if (hearts) draw_heart(pet->surface.pixels, size);
  windowSize.cx = windowSize.cy = size;
  pet->rendered = CALL(UpdateLayeredWindow)(pet->hwnd, NULLPTR, &destination, &windowSize,
                                           pet->surface.memdc, &sourcePoint, 0, &blend, ULW_ALPHA) != 0;
  if (pet->rendered) {
    pet->renderedFrame = frame;
    pet->renderedGesture = pose;
    pet->renderedDirection = pet->motion.direction;
    pet->renderedHearts = hearts;
    pet->renderedX = destination.x;
    pet->renderedY = destination.y;
  }
}

#endif
