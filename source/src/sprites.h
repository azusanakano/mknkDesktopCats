#ifndef MKNK_SPRITES_H
#define MKNK_SPRITES_H

extern const BYTE _binary_sprites_rle_start[];
extern const BYTE _binary_sprites_rle_end[];

static BYTE* g_spriteMemory;
static BYTE* g_frames[PET_COUNT][FRAME_COUNT];
static BYTE* g_runFrames[PET_COUNT][RUN_POSES];

static DWORD read_u32(const BYTE* p) {
  return (DWORD)p[0] | ((DWORD)p[1] << 8) | ((DWORD)p[2] << 16) | ((DWORD)p[3] << 24);
}

static void free_sprites(void) {
  if (g_spriteMemory) CALL(HeapFree)(g_heap, 0, g_spriteMemory);
  g_spriteMemory = NULLPTR;
  mem_zero(g_frames, sizeof(g_frames));
  mem_zero(g_runFrames, sizeof(g_runFrames));
}

static int decode_frame(BYTE* dest, const BYTE* source, DWORD size) {
  const BYTE* end = source + size;
  DWORD pixel = 0;
  while (source < end) {
    BYTE tag = *source++;
    DWORD run = tag & 0x7Fu;
    if (!run || pixel + run > SOURCE_W * SOURCE_H) return 0;
    if (!(tag & 0x80u)) {
      DWORD bytes = run * 4u;
      if ((SIZE_T)(end - source) < bytes) return 0;
      mem_copy(dest + (SIZE_T)pixel * 4u, source, bytes);
      source += bytes;
    }
    pixel += run;
  }
  return pixel == SOURCE_W * SOURCE_H;
}

/* MKCT v2 stores a packed directory followed by contiguous frame payloads.
   Validate all ranges before allocating the decoded images or publishing slots. */
static int valid_sprite_layout(const BYTE* blob, SIZE_T blobSize) {
  const int totalFrames = PET_COUNT * (FRAME_COUNT + RUN_POSES);
  SIZE_T next = 28u + (SIZE_T)totalFrames * 8u;
  if (!blob || blobSize < next || blob[0] != 'M' || blob[1] != 'K' || blob[2] != 'C' || blob[3] != 'T') return 0;
  if (read_u32(blob + 4) != 2u || read_u32(blob + 8) != SOURCE_W || read_u32(blob + 12) != SOURCE_H) return 0;
  if (read_u32(blob + 16) != PET_COUNT || read_u32(blob + 20) != FRAME_COUNT ||
      read_u32(blob + 24) != PET_COUNT * RUN_POSES) return 0;
  for (int i = 0; i < totalFrames; i++) {
    DWORD offset = read_u32(blob + 28 + i * 8);
    DWORD size = read_u32(blob + 32 + i * 8);
    if (offset != next || !size || size > blobSize - next) return 0;
    next += size;
  }
  return next == blobSize;
}

static int decode_sprites(const BYTE* blob, SIZE_T blobSize) {
  const DWORD expectedPixels = SOURCE_W * SOURCE_H;
  const int baseFrames = PET_COUNT * FRAME_COUNT;
  const int totalFrames = baseFrames + PET_COUNT * RUN_POSES;
  if (g_spriteMemory || !valid_sprite_layout(blob, blobSize)) return 0;
  g_spriteMemory = (BYTE*)CALL(HeapAlloc)(g_heap, HEAP_ZERO_MEMORY,
    (SIZE_T)totalFrames * expectedPixels * 4u);
  if (!g_spriteMemory) return 0;

  for (int index = 0; index < totalFrames; index++) {
    DWORD offset = read_u32(blob + 28 + index * 8);
    DWORD size = read_u32(blob + 32 + index * 8);
    BYTE* dest = g_spriteMemory + (SIZE_T)index * expectedPixels * 4u;
    if (!decode_frame(dest, blob + offset, size)) {
      free_sprites();
      return 0;
    }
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
