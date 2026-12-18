#ifndef MKNK_SIMULATION_H
#define MKNK_SIMULATION_H

/* State changes and the shared Windows timer. The renderer advances each
   gait at most once per update, even if several behavior ticks are due. */
static void begin_pet_state(Pet* pet, int state) {
  pet_behavior_begin(&pet->behavior, state);
  pet->behaviorMs = 0;
  pet->frame = pet_behavior_frame(&pet->behavior, pet->reference.slot);
  pet->y = pet->baseY;
  pet->motionFresh = 1;
}

static int pet_active(const Pet* pet) {
  return pet->visible && !pet->dragging && !g_settings.paused && !g_fullscreenHidden;
}

/* Behavior selects the pose family; only a walking family advances the
   supplied eight-frame clock. Resting never consumes that clock. */
static void update_pet(Pet* pet) {
  if (!pet_active(pet)) return;
  if (pet->loveTicks > 0) pet->loveTicks--;
  pet_behavior_tick(&pet->behavior);
  if (!pet->behavior.elapsedTicks) pet->motionFresh = 1;
  pet->frame = pet_behavior_frame(&pet->behavior, pet->reference.slot);
  pet->y = pet->baseY - pet_behavior_jump_offset(&pet->behavior, g_sizes[g_settings.sizeIndex]);
}

static void maybe_start_interaction(void) {
  int size = g_sizes[g_settings.sizeIndex];
  Pet* a = &g_pets[0];
  Pet* b = &g_pets[1];
  if (!pet_active(a) || !pet_active(b)) return;
  if (g_interactionCooldown > 0) { g_interactionCooldown--; return; }
  if (!pet_behavior_moves(&a->behavior) || !pet_behavior_moves(&b->behavior)) return;
  if (int_abs((a->x + size / 2) - (b->x + size / 2)) < size * 2 / 3 &&
      int_abs(a->baseY - b->baseY) < size / 3) {
    if (a->x < b->x) { a->direction = 1; b->direction = -1; }
    else { a->direction = -1; b->direction = 1; }
    begin_pet_state(a, STATE_ALERT);
    begin_pet_state(b, STATE_ALERT);
    a->loveTicks = b->loveTicks = 64;
    g_interactionCooldown = 600;
  }
}

/* Only a meeting can reset both individual clocks. Advance up to each
   meeting check before consuming the rest of a late timer interval. */
static void advance_behavior(Pet* pet, unsigned int elapsed) {
  if (!pet_active(pet)) return;
  pet->behaviorMs += elapsed;
  while (pet->behaviorMs >= SIMULATION_MS) {
    pet->behaviorMs -= SIMULATION_MS;
    update_pet(pet);
  }
}

static void update_simulation(unsigned int elapsed) {
  int together = pet_active(&g_pets[0]) && pet_active(&g_pets[1]);
  while (elapsed) {
    unsigned int step = elapsed;
    if (together && step > SIMULATION_MS - g_interactionMs)
      step = SIMULATION_MS - g_interactionMs;
    for (int i = 0; i < PET_COUNT; i++) advance_behavior(&g_pets[i], step);
    elapsed -= step;
    if (together) {
      g_interactionMs += step;
      if (g_interactionMs == SIMULATION_MS) {
        g_interactionMs = 0;
        maybe_start_interaction();
      }
    }
  }
}

/* Poses keep their source coordinates; continuous window movement shares
   their clock, with a fixed per-cat floor offset only for placement. */
static void update_reference_walk(Pet* pet, unsigned int elapsed) {
  RECT area;
  if (!pet_active(pet)) return;
  if (!pet_behavior_moves(&pet->behavior)) return;
  get_work_area(pet, &area);
  if (area.left >= area.right || area.top >= area.bottom) return;
  /* Time spent in the previous resting action must not advance a new walk. */
  if (pet->motionFresh) { pet->motionFresh = 0; elapsed = 0; }
  if (pet->behavior.state == STATE_RUN) elapsed *= 2u;
  int galloping = uses_run_gait(pet->behavior.state, g_settings.speedIndex);
  if (galloping) run_advance(&pet->reference, elapsed, g_speeds[g_settings.speedIndex]);
  else reference_advance(&pet->reference, elapsed, g_speeds[g_settings.speedIndex]);
  int size = g_sizes[g_settings.sizeIndex];
  unsigned int stride = pet->id == 1 ? ONYANKOPON_STRIDE : REFERENCE_STRIDE;
  if (galloping) stride = RUN_STRIDE;
  int step = reference_step_pixels(&pet->reference, (unsigned int)size, stride);
  pet->x += pet->direction * step;
  int right = int_max(area.left, area.right - size);
  if (pet->x <= area.left) { pet->x = area.left; pet->direction = 1; }
  else if (pet->x >= right) { pet->x = right; pet->direction = -1; }
  pet->baseY = int_clamp(pet->baseY, area.top, int_max(area.top, area.bottom - ground_offset(pet->id, size)));
  pet->y = pet->baseY;
  pet->frame = walk_frames[pet->reference.slot];
}

#define IDLE_TIMER_MS 200u

static UINT pet_timer_interval(const Pet* pet) {
  if (!pet_active(pet)) return IDLE_TIMER_MS;
  int state = pet->behavior.state;
  if (state == STATE_RUN && g_settings.speedIndex == 2) return RUN_FAST_TIMER_MS;
  if (pet_behavior_moves(&pet->behavior) || state == STATE_JUMP) return TIMER_MS;
  if (state == STATE_SLEEP || state == STATE_STRETCH || state == STATE_ALERT) return IDLE_TIMER_MS;
  return SIMULATION_MS;
}

static void refresh_timer(void) {
  UINT wanted = IDLE_TIMER_MS;
  for (int i = 0; i < PET_COUNT; i++) {
    UINT interval = pet_timer_interval(&g_pets[i]);
    if (interval < wanted) wanted = interval;
  }
  if (g_controller && wanted != g_timerMs &&
      CALL(SetTimer)(g_controller, TIMER_ID, wanted, NULLPTR)) g_timerMs = wanted;
}

#endif
