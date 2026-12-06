#ifndef MKNK_GESTURE_ANIMATION_H
#define MKNK_GESTURE_ANIMATION_H

#include "pet_behavior.h"

/* A pose is also a repaint key. Holds share a key, and zero means that the
   original cached sprite can be used. One behavior tick is 50 ms. */
enum GestureKind { GESTURE_BLINK = 1, GESTURE_TILT, GESTURE_BOW, GESTURE_LOOK,
                   GESTURE_REVIEW, GESTURE_WAVE, GESTURE_TYPE };

static int gesture_clamp(int n, int low, int high) {
  return n < low ? low : n > high ? high : n;
}

static int gesture_abs(int n) { return n < 0 ? -n : n; }

/* Rise from rest, hold the peak, return gently to rest. */
static int gesture_pulse(int tick, int start, int rise, int hold, int fall, int peak) {
  int t = tick - start;
  if (t <= 0 || t >= rise + hold + fall) return 0;
  if (t < rise) return (t * peak + rise / 2) / rise;
  if (t < rise + hold) return peak;
  return ((rise + hold + fall - t) * peak + fall / 2) / fall;
}

static int gesture_pose(int state, unsigned int elapsedTicks) {
  int t = (int)(elapsedTicks % 256u), kind, phase;
  switch (state) {
    case STATE_SIT:
      kind = GESTURE_BLINK;
      phase = gesture_pulse(t % 54, 12, 2, 1, 3, 8);
      break;
    case STATE_TILT:
      kind = GESTURE_TILT;
      phase = gesture_pulse(t, 3, 10, 19, 13, 12);
      break;
    case STATE_BOW:
      kind = GESTURE_BOW;
      phase = gesture_pulse(t, 1, 12, 10, 13, 12);
      break;
    case STATE_LOOK:
      kind = GESTURE_LOOK;
      /* Follow an arc in one direction, then turn and scan the other side. */
      phase = gesture_pulse(t, 1, 12, 8, 14, 12)
            - gesture_pulse(t, 36, 14, 12, 16, 12);
      if (!phase) return 0;
      phase += 13;
      break;
    case STATE_REVIEW:
      kind = GESTURE_REVIEW;
      phase = gesture_pulse(t, 0, 9, 6, 8, 12)
            + gesture_pulse(t, 23, 7, 5, 10, 9);
      break;
    case STATE_PAW:
      kind = GESTURE_WAVE;
      phase = gesture_pulse(t, 0, 6, 1, 7, 12)
            + gesture_pulse(t, 12, 6, 2, 8, 11);
      break;
    case STATE_TYPE:
      /* The paw rises, hovers briefly, then lands on the keyboard. */
      return GESTURE_TYPE * 32 + gesture_pulse(t % 11, 0, 5, 1, 3, 8);
    default: return 0;
  }
  return phase ? kind * 32 + phase : 0;
}

typedef struct GestureOffsets {
  int angle;       /* sine of head roll, scaled by 256 */
  int side, drop;  /* displacement of the head on the 425px original */
  int turn;        /* yaw of the face beneath the ears */
  int shorten;     /* vertical foreshortening during a nod */
  int eyelid;      /* 0=open, 8=closed */
  int pawLift;
  int laptop;
} GestureOffsets;

static GestureOffsets gesture_offsets(int pose) {
  GestureOffsets g = {0};
  int phase = pose % 32;
  switch (pose / 32) {
    case GESTURE_BLINK: g.eyelid = phase; break;
    case GESTURE_TILT:  g.angle = 5 * phase; g.side = phase / 3; break;
    case GESTURE_BOW:
      g.drop = phase * 2; g.shorten = phase * 3; g.eyelid = phase * 8 / 12;
      break;
    case GESTURE_LOOK:
      phase -= 13;
      g.side = phase; g.drop = -(12 - gesture_abs(gesture_abs(phase) * 2 - 12)) / 2;
      g.angle = phase * 2; g.turn = phase;
      break;
    case GESTURE_REVIEW:
      g.drop = phase; g.shorten = phase * 2; g.angle = -phase * 2; break;
    case GESTURE_WAVE: g.pawLift = phase * 4; break;
    case GESTURE_TYPE: g.pawLift = phase * 2; g.laptop = 1; break;
  }
  return g;
}

/* Compress the visible eye between its upper and lower lids. Samples just
   above/below the eye supply the cat's own fur as the opening narrows. */
static int gesture_lid(int x, int y, int cx, int cy, int slope, int width,
                       int amount, int *crease) {
  int dx = x - cx * 64;
  if (gesture_abs(dx) >= width * 64) return 0;
  int dy = y - cy * 64 - dx * slope / 64;
  int d = gesture_abs(dy);
  int radius = 8 * 64 - (dx * dx / (width * width * 8));
  if (radius < 16 || d >= radius + 7 * 64) return 0;
  if (amount >= 6) {
    int distance = gesture_abs(dy + radius / 8);
    int opacity = gesture_clamp(140 - distance, 0, 126) * (amount - 5) / 3;
    *crease += opacity * gesture_clamp(radius, 0, 160) / 160;
  }
  int travel = radius * amount / 8;
  int opening = radius - travel;
  if (d <= opening && opening > 0) travel = travel * d / opening;
  else if (d > opening) travel = travel * (radius + 7 * 64 - d) /
                                          (radius + 7 * 64 - opening);
  return dy <= 0 ? -travel : travel;
}

/* Inverse-map the head around its neck, blending the deformation away across
   the shoulders. Coordinates and return values use 1/64 of an original pixel. */
static void gesture_head(const GestureOffsets *g, int pet, int x, int y,
                         int *sampleX, int *sampleY, int *crease) {
  int neckX = pet ? 188 : 168, neckY = pet ? 164 : 172;
  int weight = gesture_clamp((neckY + 69 - y) * 4, 0, 256);
  int shoulder = gesture_clamp((neckX + 119 - x) * 4, 0, 256);
  weight = weight * shoulder / 256;
  int dx = x - neckX - g->side, dy = y - neckY - g->drop;
  int cosineLoss = g->angle * g->angle / 512;
  *sampleX += ((g->angle * dy - cosineLoss * dx) / 4 - g->side * 64) * weight / 256;
  *sampleY += ((-g->angle * dx + (g->shorten - cosineLoss) * dy) / 4 -
               g->drop * 64) * weight / 256;
  if (g->turn) {
    /* The projecting muzzle travels farther than the sides of the skull.
       Taper to zero at the cheeks and ears so their outlines stay intact. */
    int cheek = gesture_clamp(60 - gesture_abs(*sampleX / 64 - (pet ? 188 : 164)), 0, 60);
    int muzzle = gesture_clamp(62 - gesture_abs(*sampleY / 64 - (pet ? 140 : 151)), 0, 62);
    *sampleX -= g->turn * cheek * muzzle / 54;
  }
  if (g->eyelid && y < 195) {
    if (pet) {
      *sampleY += gesture_lid(*sampleX, *sampleY, 165, 122, 22, 12, g->eyelid, crease);
      *sampleY += gesture_lid(*sampleX, *sampleY, 208, 116, -25, 12, g->eyelid, crease);
    } else {
      *sampleY += gesture_lid(*sampleX, *sampleY, 145, 128, 31, 10, g->eyelid, crease);
      *sampleY += gesture_lid(*sampleX, *sampleY, 185, 135, -18, 11, g->eyelid, crease);
    }
  }
}

/* The reaching portrait already separates the near paw from the silhouette.
   Lift it progressively towards the tip while keeping the toes of the far
   leg and the rest of the body planted. */
static void gesture_paw(int pet, int x, int y, int lift, int *sx, int *sy) {
  int tipX = pet ? 77 : 94, tipY = pet ? 289 : 306;
  int pivot = pet ? 169 : 164;
  int arm = gesture_clamp((pivot - x) * 256 / (pivot - tipX), 0, 256);
  int upper = gesture_clamp((y - (tipY - 99)) * 6, 0, 256);
  int sample = y * 64 + lift * arm * upper / 1024;
  if (x >= 116 && x < pivot) {
    /* Where the two legs cross, restrict the inverse map to the front
       forearm. Pixels below the gap belong to the stationary back paw. */
    int gap = (pet ? 323 : 318) - (x - 120) * 3 / 4;
    if (y >= gap) return;
    if (sample > gap * 64) {
      /* Reveal the far shin along its own diagonal, borrowing a strip of
         fur from directly below the part hidden in the original portrait. */
      int reveal = gap - y;
      *sx -= reveal * 52;
      *sy = (gap + reveal) * 64;
      return;
    }
  }
  *sy = sample;
}

static void gesture_sample(unsigned char *out, const unsigned char *original,
                           int sx, int sy) {
  if (sx < 0 || sy < 0 || sx > 424 * 64 || sy > 424 * 64) {
    out[0] = out[1] = out[2] = out[3] = 0;
    return;
  }
  int x = sx / 64, y = sy / 64, fx = sx % 64, fy = sy % 64;
  const unsigned char *p = original + (y * 425 + x) * 4;
  if (!(fx | fy)) {
    for (int c = 0; c < 4; c++) out[c] = p[c];
    return;
  }
  int right = x < 424 ? 4 : 0, below = y < 424 ? 425 * 4 : 0;
  for (int c = 0; c < 4; c++) {
    int top = p[c] * (64 - fx) + p[right + c] * fx;
    int bottom = p[below + c] * (64 - fx) + p[below + right + c] * fx;
    out[c] = (unsigned char)((top * (64 - fy) + bottom * fy + 2048) / 4096);
  }
}

/* Paint the laptop in the reaching portrait's coordinate system. The base
   passes under the painted paw; the back of the screen is in front of it. */
static void gesture_laptop(unsigned char *p, int x, int y, int pet) {
  int dx = x - 27, hinge = 329 - dx / 5 - (pet ? 9 : 0);
  int depth = y - hinge;
  int left = 27 + depth * 2, right = 99 + depth * 2;
  if (depth >= 0 && depth <= 17 && x >= left && x <= right) {
    int material = depth >= 14 ? 55 : 138;
    if (depth < 11 && depth > 2 && x > left + 4 && x < right - 4)
      material = (depth % 3 == 0 || (x - left) % 7 == 0) ? 124 : 64;
    int behind = 255 - p[3];
    p[0] += (unsigned char)((material + 9) * behind / 255);
    p[1] += (unsigned char)((material + 4) * behind / 255);
    p[2] += (unsigned char)(material * behind / 255);
    p[3] = 255;
  }
  /* Sloped, chamfered lid with a satin edge and a small circular inlay. */
  int up = -depth, edge = x - (27 - up / 4);
  if (up >= 0 && up <= 68 && edge >= 0 && edge <= 72 &&
      !(up >= 66 && (edge < 2 || edge > 70))) {
    int gray = 68 + up / 4 + (72 - edge) / 8;
    if (up == 68 || edge < 2) gray = 168;
    if (up < 3 || edge > 70) gray = 42;
    int lx = edge - 37, ly = up - 35;
    int radius = lx * lx + ly * ly;
    if (radius >= 7 && radius <= 18) gray = 157;
    p[0] = (unsigned char)(gray + 11); p[1] = (unsigned char)(gray + 5);
    p[2] = (unsigned char)gray; p[3] = 255;
  }
}

static void gesture_headphones(unsigned char *p, int x, int y, int pet) {
  int cx = pet ? 150 : 146, cy = pet ? 165 : 158;
  int dx = x - cx, dy = y - cy;
  int radius = dx * dx + dy * dy;
  int gray = -1;
  if (dy <= 0 && radius >= 47 * 47 && radius <= 54 * 54)
    gray = radius >= 52 * 52 ? 78 : radius >= 50 * 50 ? 56 : 35;
  int cupX = dx - 48, cupY = dy + 2;
  int oval = cupX * cupX * 3 + cupY * cupY;
  if (oval <= 360) {
    gray = oval >= 255 ? 32 : oval >= 179 ? 68 : 50 - cupY / 3;
    if (oval < 58) gray = 84;
  }
  if (gray >= 0) {
    p[0] = (unsigned char)(gray + 9); p[1] = (unsigned char)(gray + 4);
    p[2] = (unsigned char)gray; p[3] = 255;
  }
}

/* Input is the immutable, premultiplied BGRA rest frame. Sample in canonical
   coordinates so a left-facing cat mirrors its anatomy and props together. */
static void gesture_render(unsigned char *dest, const unsigned char *original425,
                           int size, int direction, int petId, int pose) {
  GestureOffsets g = gesture_offsets(pose);
  int head = g.angle || g.side || g.drop || g.eyelid;
  for (int py = 0; py < size; py++) {
    int y = py * 425 / size;
    for (int px = 0; px < size; px++) {
      int x = px * 425 / size;
      if (direction < 0) x = 424 - x;
      int sx = x * 64, sy = y * 64, crease = 0;
      if (head && y < 245 && x < 307) gesture_head(&g, petId, x, y, &sx, &sy, &crease);
      if (g.pawLift && x < 200 && y > 186 && y < 350)
        gesture_paw(petId, x, y, g.pawLift, &sx, &sy);
      unsigned char *p = dest + (py * size + px) * 4;
      gesture_sample(p, original425, sx, sy);
      if (crease) for (int c = 0; c < 3; c++) p[c] = (unsigned char)(p[c] * (256 - crease) / 256);
      if (g.laptop) {
        if (x < 151 && y > 230 && y < 365) gesture_laptop(p, x, y, petId);
        if (x >= 85 && x <= 209 && y > 93 && y < 189) gesture_headphones(p, x, y, petId);
      }
    }
  }
}

#endif
