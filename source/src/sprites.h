#ifndef MKNK_SPRITES_H
#define MKNK_SPRITES_H

extern const BYTE _binary_sprites_rle_start[];
extern const BYTE _binary_sprites_rle_end[];

static BYTE* g_spriteMemory;
static BYTE* g_frames[PET_COUNT][FRAME_COUNT];
static BYTE* g_runFrames[PET_COUNT][RUN_POSES];

/* A null destination validates the header and every frame range before
   allocation. For decoding, supply a separate zeroed buffer of exactly
   capacity bytes. No frame pointers are published until decoding succeeds. */
int sprite_decode(const BYTE* blob, SIZE_T length, BYTE* output, SIZE_T capacity);

static void free_sprites(void) {
  if (g_spriteMemory) CALL(HeapFree)(g_heap, 0, g_spriteMemory);
  g_spriteMemory = NULLPTR;
  mem_zero(g_frames, sizeof(g_frames));
  mem_zero(g_runFrames, sizeof(g_runFrames));
}

static int decode_sprites(const BYTE* blob, SIZE_T blobSize) {
  const DWORD expectedPixels = SOURCE_W * SOURCE_H;
  const int baseFrames = PET_COUNT * FRAME_COUNT;
  const int totalFrames = baseFrames + PET_COUNT * RUN_POSES;
  const SIZE_T capacity = (SIZE_T)totalFrames * expectedPixels * 4u;
  if (g_spriteMemory || !sprite_decode(blob, blobSize, NULLPTR, 0)) return 0;
  BYTE* pixels = (BYTE*)CALL(HeapAlloc)(g_heap, HEAP_ZERO_MEMORY, capacity);
  if (!pixels) return 0;
  if (!sprite_decode(blob, blobSize, pixels, capacity)) {
    CALL(HeapFree)(g_heap, 0, pixels);
    return 0;
  }
  g_spriteMemory = pixels;
  for (int index = 0; index < totalFrames; index++) {
    BYTE* dest = pixels + (SIZE_T)index * expectedPixels * 4u;
    if (index < baseFrames) g_frames[index / FRAME_COUNT][index % FRAME_COUNT] = dest;
    else {
      int run = index - baseFrames;
      g_runFrames[run / RUN_POSES][run % RUN_POSES] = dest;
    }
  }
  return 1;
}

static int init_sprites(void) {
  return decode_sprites(_binary_sprites_rle_start,
                        (SIZE_T)(_binary_sprites_rle_end - _binary_sprites_rle_start));
}

#define CACHED_FRAMES_PER_CAT (FRAME_COUNT + RUN_POSES)

static const BYTE* frame_pixels(int petId, int frame) {
  if (frame < FRAME_COUNT) return g_frames[petId][frame];
  return g_runFrames[petId][frame - FRAME_COUNT];
}

#endif
