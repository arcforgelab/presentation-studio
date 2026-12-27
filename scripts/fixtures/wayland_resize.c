// Regression fixture for the operator under verify_virtual_displays.py.
// Refuses all other displays, including the user's Wayland desktop.
#include "fake-input.h"
#include "plasma-window-management.h"
#include <linux/input-event-codes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <unistd.h>
#include <wayland-client.h>
static struct org_kde_kwin_fake_input *controls = NULL;
static struct org_kde_plasma_window_management *manager = NULL;
struct frame {
  char name[246];
  int x, y, w, h, gone, pid;
};
static struct frame frames[48];
static int n = 0;
static int events(const void *u, void *target, uint32_t code,
                  const struct wl_message *msg, union wl_argument *a) {
  struct frame *f = wl_proxy_get_user_data(target);
  if (f) {
    if (!strcmp(msg->name, "geometry")) {
      f->x = a[0].i;
      f->y = a[1].i;
      f->w = a[2].u;
      f->h = a[3].u;
    }
    if (!strcmp(msg->name, "title_changed"))
      snprintf(f->name, sizeof f->name, "%s", a[0].s);
    if (!strcmp(msg->name, "unmapped"))
      f->gone = 1;
    if (!strcmp(msg->name, "pid_changed"))
      f->pid = a[0].u;
  } else if (!strcmp(msg->name, "window_with_uuid") && n < 48) {
    struct org_kde_plasma_window *wnd =
        org_kde_plasma_window_management_get_window_by_uuid(manager, a[1].s);
    wl_proxy_add_dispatcher((struct wl_proxy *)wnd, events, NULL, &frames[n++]);
  }
  return 0;
}
static void bind_global(void *data, struct wl_registry *r, uint32_t name,
                        const char *iface, uint32_t version) {
  if (!strcmp(iface, "org_kde_kwin_fake_input") && version >= 5) {
    controls = wl_registry_bind(r, name, &org_kde_kwin_fake_input_interface, 5);
  } else if (!strcmp(iface, "org_kde_plasma_window_management") &&
             version >= 16) {
    manager = wl_registry_bind(r, name,
                               &org_kde_plasma_window_management_interface, 16);
    wl_proxy_add_dispatcher((struct wl_proxy *)manager, events, NULL, NULL);
  }
}
static void removed(void *a, struct wl_registry *b, uint32_t c) {}
int main() {
  const char *dir = getenv("XDG_RUNTIME_DIR"),
             *socket = getenv("WAYLAND_DISPLAY");
  if (!dir ||
      strncmp(dir, "/tmp/presentation-studio-test-",
              strlen("/tmp/presentation-studio-test-")) ||
      strchr(dir + 5, '/') || !socket ||
      strcmp(socket, "wayland-studio-test") || getenv("WAYLAND_SOCKET"))
    return 5;
  struct stat st;
  if (lstat(dir, &st) || !S_ISDIR(st.st_mode) || st.st_uid != getuid() ||
      (st.st_mode & 077))
    return 6;
  struct wl_display *d = wl_display_connect(socket);
  if (!d)
    return 7;
  struct wl_registry *registry = wl_display_get_registry(d);
  const struct wl_registry_listener lst = {bind_global, removed};
  wl_registry_add_listener(registry, &lst, NULL);
  if (wl_display_roundtrip(d) < 0 || !manager || !controls)
    return 8;
  org_kde_kwin_fake_input_authenticate(controls, "Ekkya Studio QA",
                                       "Isolated frameless settings test");
  char line[80];
  while (fgets(line, sizeof(line), stdin)) {
    int a, b;
    if (sscanf(line, "xy %d %d", &a, &b) == 2)
      org_kde_kwin_fake_input_pointer_motion_absolute(
          controls, wl_fixed_from_int(a), wl_fixed_from_int(b));
    else if (sscanf(line, "button %d", &a) == 1)
      org_kde_kwin_fake_input_button(controls, BTN_LEFT, a);
    else if (sscanf(line, "key %d %d", &a, &b) == 2)
      org_kde_kwin_fake_input_keyboard_key(controls, a, b);
    if (wl_display_roundtrip(d) < 0 || wl_display_roundtrip(d) < 0)
      return 11;
    if (line[0] == '?') {
      for (int i = 0; i < n; i++) {
        struct frame *f = &frames[i];
        if (!f->gone && !strncmp(f->name, "Ekkya", 5))
          printf("%d %d %d %d %d %s\n", f->pid, f->x, f->y, f->w, f->h,
                 f->name);
      }
    }
    puts("OK");
    fflush(stdout);
  }
  wl_display_disconnect(d);
  return 0;
}
