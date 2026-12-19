#ifndef MKNK_SIMULATION_H
#define MKNK_SIMULATION_H

/* The UI owns visibility, capture, monitor bounds and the shared Win32 timer.
   Neither a window handle nor a callback is needed inside the simulation. */
static void begin_pet_state(Pet* pet, int state) {
  motion_begin(&pet->motion, state);
}

static int pet_active(const Pet* pet) {
  return pet->visible && !pet->dragging && !g_settings.paused && !g_fullscreenHidden;
}

static void update_simulation(unsigned int elapsed) {
  Pet* a = &g_pets[0];
  Pet* b = &g_pets[1];
  motion_simulate(&a->motion, &b->motion, &g_meeting, pet_active(a), pet_active(b),
                  g_sizes[g_settings.sizeIndex], elapsed);
}

static void update_reference_walk(Pet* pet, unsigned int elapsed) {
  RECT area;
  if (!pet_active(pet) || !pet_behavior_moves(&pet->motion.behavior)) return;
  if (!get_work_area(pet, &area)) return;
  int size = g_sizes[g_settings.sizeIndex];
  area.right = int_max(area.left, area.right - size);
  area.bottom = int_max(area.top, area.bottom - ground_offset(pet->id, size));
  unsigned int stride = pet->id == 1 ? ONYANKOPON_STRIDE : REFERENCE_STRIDE;
  motion_walk(&pet->motion, &area, size, g_settings.speedIndex, stride, elapsed);
}

#define IDLE_TIMER_MS 200u

static UINT pet_timer_interval(const Pet* pet) {
  if (!pet_active(pet)) return IDLE_TIMER_MS;
  return pet_behavior_timer(&pet->motion.behavior, g_settings.speedIndex);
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
