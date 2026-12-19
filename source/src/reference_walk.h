#ifndef MKNK_REFERENCE_WALK_H
#define MKNK_REFERENCE_WALK_H

/* The supplied JPEG has no durations. Normal playback is 8 full-body
   images / 1.2 seconds. Speed changes only the time spent on each image. */
#define REFERENCE_FRAME_UNITS 300u
#define REFERENCE_FRAME_COUNT 8u
#define REFERENCE_STRIDE 48u
#define ONYANKOPON_STRIDE 112u

typedef struct ReferenceWalk {
  unsigned int phaseUnits;
  unsigned int distanceRemainder;
  unsigned int motionUnits;
  int slot;
} ReferenceWalk;

/* Never omit an image. A late Windows timer slows playback instead of
   jumping to a later pose. The caller freezes this clock when not visible,
   paused or dragged. No memory allocation or rendering occurs here. */
_Static_assert(sizeof(ReferenceWalk) == 16, "gait ABI");
int reference_advance(ReferenceWalk* clock, unsigned int elapsedMs, int speed);
int reference_step_pixels(ReferenceWalk* clock, unsigned int size, unsigned int stride);

#endif
