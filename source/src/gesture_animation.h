#ifndef MKNK_GESTURE_ANIMATION_H
#define MKNK_GESTURE_ANIMATION_H

#include "pet_behavior.h"

/* A pose is also a repaint key. Holds share a key, and zero means that the
   original cached sprite can be used. One behavior tick is 50 ms. */
int gesture_pose(int state, unsigned int elapsedTicks);

/* The input is one immutable 425 x 425 premultiplied BGRA frame. The
   separate destination holds size x size pixels, with 1 <= size <= 425.
   Pose zero scales a complete sprite for the cache or its fallback. */
void gesture_render(unsigned char* dest, const unsigned char* original425,
                    int size, int direction, int petId, int pose);
void draw_heart(unsigned char* pixels, int size);

#endif
